//! 设备规格扩展：把远程驱动接入 `PGOPEN` 规格串体系。
//!
//! - [`register_all`]：注册文件设备（复用 `pgpl_drivers::spec`）后
//!   追加 `"RMT"`（远程显示）；
//! - [`open_spec`]：`"host:port/RMT"`（或 `"unix:路径/RMT"` 之外的纯
//!   Unix socket 路径）构造 [`RemoteDriver`]，其余规格串回落到
//!   [`pgpl_drivers::spec::open_driver`] 的文件设备工厂。
//!
//! 设备注册表位于内核（`pgpl_kern::inquire`），因此 `PGQDT`/`PGLDEV`
//! 能看到 `RMT`；实际工厂由本模块提供（内核不依赖任何具体驱动）。

use pgpl_kern::driver::{DevError, Driver};
use pgpl_kern::inquire;

/// 注册全部设备类型（含 `RMT`）。重复调用会覆盖同名表项，幂等。
pub fn register_all() {
    pgpl_drivers::spec::register_all();
    inquire::register(
        "RMT",
        "remote screen: viewer on localhost (SSH-tunnelable)",
        false,
    );
}

/// 打开设备：`RMT` 类型走远程驱动，其余回落文件设备工厂。
///
/// 规格串示例：`"localhost:7777/RMT"`、`"127.0.0.1:7000/RMT"`、
/// `"page1/PS"`、`"/PNG"`。
pub fn open_spec(spec: &str) -> Result<Box<dyn Driver + Send>, DevError> {
    let s = pgpl_drivers::spec::parse(spec);
    if s.typ == "RMT" {
        let addr = s.file.unwrap_or_else(|| "localhost:7777".to_string());
        return Ok(Box::new(crate::driver::RemoteDriver::new(addr)));
    }
    pgpl_drivers::spec::open_driver(spec)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pgpl_kern::driver::Driver;

    #[test]
    fn registry_contains_rmt() {
        register_all();
        let hit = (1..=inquire::n_devices())
            .find_map(|i| inquire::device_at(i).filter(|d| d.typ == "RMT"));
        assert!(hit.is_some(), "RMT 应已注册进内核设备表");
        let d = hit.unwrap();
        assert!(!d.hardcopy, "远程显示是交互设备");
    }

    #[test]
    fn open_spec_routes_rmt() {
        let d = open_spec("127.0.0.1:7000/RMT").expect("RMT 规格串应成功构造驱动");
        assert_eq!(d.name(), "RMT");
        assert_eq!(d.page_size(), (850, 680));
        let caps = d.caps();
        assert!(caps.can_display && caps.interactive);
    }

    #[test]
    fn open_spec_falls_back_to_files() {
        let dir = std::env::temp_dir().join("pgpl-remote-spec");
        std::fs::create_dir_all(&dir).unwrap();
        // 绝对路径必须带显式类型（最后一个 '/' 后是类型，与原版 PGOPEN 一致）
        let path = dir.join("x.svg");
        let spec = format!("{}/SVG", path.display());
        let d = open_spec(&spec).expect("文件规格串应回落成功");
        assert_eq!(d.name(), "SVG");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn open_spec_unknown_type_fails() {
        let err = match open_spec("/NOPE") {
            Ok(_) => panic!("未知类型应失败"),
            Err(e) => e,
        };
        assert!(matches!(err, DevError::Open(_)));
    }
}
