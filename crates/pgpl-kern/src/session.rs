//! 多设备会话：对应原版 `PGSLCT` 的多开放设备切换。
//!
//! 原版 PGPLOT 允许同时打开多个设备（`PGOPEN` 返回 1-based 设备号），
//! `PGSLCT(ID)` 把后续绘图切到第 ID 个设备；切换失败时告警并保持
//! 原选择（`pgslct.f`）。本模块提供 [`Session`] 管理一组
//! `PlotDevice<Box<dyn Driver + Send>>`：
//!
//! - [`Session::add`]：打开驱动并登记，返回 1-based 设备号；
//! - [`Session::slct`]：切换当前设备（对应 `PGSLCT` 的两种告警分支）；
//! - [`Session::current_mut`]：对当前设备继续绘图。
//!
//! 为让 `Box<dyn Driver + Send>` 可直接作为驱动使用，这里给出
//! `impl<T: Driver + ?Sized> Driver for Box<T>` 全转发实现
//! （`Driver` trait object 安全）。

use crate::device::PlotDevice;
use crate::driver::{Caps, DevError, Driver, Event, Prim, RenderCtx};

impl<T: Driver + ?Sized> Driver for Box<T> {
    fn name(&self) -> &str {
        (**self).name()
    }
    fn caps(&self) -> Caps {
        (**self).caps()
    }
    fn page_size(&self) -> (u32, u32) {
        (**self).page_size()
    }
    fn dpi(&self) -> (f32, f32) {
        (**self).dpi()
    }
    fn max_surface(&self) -> (f32, f32) {
        (**self).max_surface()
    }
    fn open(&mut self) -> Result<(), DevError> {
        (**self).open()
    }
    fn begin_page(&mut self) -> Result<(), DevError> {
        (**self).begin_page()
    }
    fn end_page(&mut self) -> Result<(), DevError> {
        (**self).end_page()
    }
    fn submit(&mut self, prims: &[Prim], ctx: &RenderCtx<'_>) {
        (**self).submit(prims, ctx)
    }
    fn erase(&mut self) -> Result<(), DevError> {
        (**self).erase()
    }
    fn present(&mut self) -> Result<(), DevError> {
        (**self).present()
    }
    fn close(&mut self) -> Result<(), DevError> {
        (**self).close()
    }
    fn poll(&mut self) -> Option<Event> {
        (**self).poll()
    }
    fn wait_event(&mut self) -> Option<Event> {
        (**self).wait_event()
    }
    fn wait_cursor(&mut self) -> Option<(f32, f32)> {
        (**self).wait_cursor()
    }
    fn scroll(&mut self, dx: f32, dy: f32) -> bool {
        (**self).scroll(dx, dy)
    }
    fn checksum(&self) -> u64 {
        (**self).checksum()
    }
}

/// 一组已打开设备 + 当前设备指针（`PGSLCT` 语义）。
#[derive(Default)]
pub struct Session {
    devices: Vec<PlotDevice<Box<dyn Driver + Send>>>,
    /// 当前设备（0-based）
    current: usize,
}

impl Session {
    /// 空会话。
    pub fn new() -> Session {
        Session::default()
    }

    /// 打开新设备并设为当前（对应 `PGOPEN` + 隐式选择）。
    /// 返回 1-based 设备号。
    pub fn add(&mut self, drv: Box<dyn Driver + Send>) -> Result<usize, DevError> {
        let mut d = PlotDevice::new(drv);
        d.open()?;
        self.devices.push(d);
        self.current = self.devices.len() - 1;
        Ok(self.devices.len())
    }

    /// 已打开设备数。
    pub fn len(&self) -> usize {
        self.devices.len()
    }

    /// 是否没有任何设备。
    pub fn is_empty(&self) -> bool {
        self.devices.is_empty()
    }

    /// 当前设备号（1-based）；空会话返回 0。
    pub fn current_id(&self) -> usize {
        if self.devices.is_empty() {
            0
        } else {
            self.current + 1
        }
    }

    /// `PGSLCT(ID)`：切换到第 `id`（1-based）个设备。
    ///
    /// 越界 / 未开告警并返回 `false`、保持原选择（同原版）。
    pub fn slct(&mut self, id: usize) -> bool {
        if id == 0 {
            if let Some(d) = self.devices.get_mut(0) {
                d.warn("PGSLCT: invalid argument");
            }
            false
        } else if id > self.devices.len() {
            if let Some(d) = self.current_mut() {
                d.warn("PGSLCT: requested device is not open");
            }
            false
        } else {
            self.current = id - 1;
            true
        }
    }

    /// 当前设备（只读）。
    pub fn current(&self) -> Option<&PlotDevice<Box<dyn Driver + Send>>> {
        self.devices.get(self.current)
    }

    /// 当前设备（可变），绘图调用走这里。
    pub fn current_mut(&mut self) -> Option<&mut PlotDevice<Box<dyn Driver + Send>>> {
        self.devices.get_mut(self.current)
    }

    /// 第 `n` 个设备（1-based，只读）。
    pub fn device(&self, n: usize) -> Option<&PlotDevice<Box<dyn Driver + Send>>> {
        if n == 0 {
            None
        } else {
            self.devices.get(n - 1)
        }
    }

    /// 关闭全部设备并清空会话。
    pub fn close_all(&mut self) {
        for d in &mut self.devices {
            let _ = d.close();
        }
        self.devices.clear();
        self.current = 0;
    }

    /// `PGCLOS`：关闭并移除当前设备；选择落到新的当前设备。
    pub fn close_current(&mut self) {
        if self.devices.is_empty() {
            return;
        }
        let i = self.current.min(self.devices.len() - 1);
        let mut d = self.devices.remove(i);
        let _ = d.close();
        self.current = self.current.min(self.devices.len().saturating_sub(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::{Caps, Prim};
    use std::cell::Cell;

    /// 具名测试驱动：`name` 字段区分设备。
    struct Drv {
        tag: &'static str,
        nprims: Cell<usize>,
    }

    impl Drv {
        fn new(tag: &'static str) -> Drv {
            Drv {
                tag,
                nprims: Cell::new(0),
            }
        }
    }

    impl Driver for Drv {
        fn name(&self) -> &str {
            self.tag
        }
        fn caps(&self) -> Caps {
            Caps {
                color: true,
                max_ci: 32,
                ..Caps::default()
            }
        }
        fn page_size(&self) -> (u32, u32) {
            (400, 300)
        }
        fn dpi(&self) -> (f32, f32) {
            (100.0, 100.0)
        }
        fn submit(&mut self, p: &[Prim], _c: &RenderCtx<'_>) {
            self.nprims.set(self.nprims.get() + p.len());
        }
        fn checksum(&self) -> u64 {
            self.nprims.get() as u64
        }
    }

    #[test]
    fn box_driver_forwards_calls() {
        // Box<dyn Driver + Send> 也能当 Driver 用（全转发）
        let b: Box<dyn Driver + Send> = Box::new(Drv::new("BOXED"));
        assert_eq!(b.name(), "BOXED");
        assert_eq!(b.page_size(), (400, 300));
        assert_eq!(b.caps().max_ci, 32);
    }

    #[test]
    fn session_add_selects_and_slct_switches() {
        let mut s = Session::new();
        assert!(s.is_empty());
        assert_eq!(s.current_id(), 0);
        let id1 = s.add(Box::new(Drv::new("ONE"))).unwrap();
        let id2 = s.add(Box::new(Drv::new("TWO"))).unwrap();
        assert_eq!((id1, id2), (1, 2));
        assert_eq!(s.current_id(), 2, "新加入的设备成为当前");
        assert_eq!(s.current().unwrap().drv.name(), "TWO");

        // 画图落在当前设备（TWO）
        s.current_mut().unwrap().env(0.0, 1.0, 0.0, 1.0, 0, 0);
        // 切回第一个设备
        assert!(s.slct(1));
        assert_eq!(s.current_id(), 1);
        s.current_mut().unwrap().env(0.0, 1.0, 0.0, 1.0, 0, 0);
        let one = s.device(1).unwrap();
        assert!(one.drv.checksum() > 0, "切回 ONE 后绘图落在 ONE");
        let two = s.device(2).unwrap();
        assert!(two.drv.checksum() > 0, "TWO 在切换前已收到图元");
    }

    #[test]
    fn slct_rejects_invalid_ids_with_warning() {
        let mut s = Session::new();
        s.add(Box::new(Drv::new("ONLY"))).unwrap();
        assert!(!s.slct(0), "0 非法");
        assert!(!s.slct(2), "未开的设备");
        assert_eq!(s.current_id(), 1, "失败保持原选择");
        assert!(s
            .current()
            .unwrap()
            .warnings()
            .iter()
            .any(|w| w.contains("PGSLCT")));
        assert!(s.slct(1));
        s.close_all();
        assert!(s.is_empty());
    }
}
