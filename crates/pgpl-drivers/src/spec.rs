//! `PGOPEN` 设备规格串解析与驱动工厂。
//!
//! 语法与原版一致（`grfile.f`/`pgopen.f` 的约定）：
//!
//! - `/TYPE` —— 只有类型，文件名取该类型缺省值；
//! - `filespec/TYPE` —— 文件名 + 类型（最后一个 `/` 之后为类型）；
//! - `filespec` —— 无类型时按扩展名推断（`.png`/`.ppm`/`.ps`/`.svg`），
//!   推断不出时回落到默认设备 `PNG`；
//! - 类型与扩展名大小写不敏感。
//!
//! [`register_all`] 把本 crate 的设备类型登记进内核驱动表
//! （`PGQDT`/`PGLDEV` 可见），[`open_driver`] 按规格串实例化
//! `Box<dyn Driver + Send>` 供 `PlotDevice::new` 使用。

use pgpl_kern::driver::Driver;
use pgpl_kern::inquire;

use crate::png::PngDriver;
use crate::ppm::PpmDriver;
use crate::ps::{Orient, PsDriver};
use crate::svg::SvgDriver;

/// 解析后的设备规格。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceSpec {
    /// 文件名（`None` 表示用类型缺省名）。
    pub file: Option<String>,
    /// 设备类型（规范化大写）。
    pub typ: String,
}

/// 解析规格串（最后一个 `/` 分隔文件名与类型）。
pub fn parse(spec: &str) -> DeviceSpec {
    let s = spec.trim();
    match s.rfind('/') {
        Some(p) => {
            let typ = s[p + 1..].trim();
            if typ.is_empty() {
                // "file/" 视为无类型
                DeviceSpec {
                    file: Some(s[..p].to_string()),
                    typ: default_type(&s[..p]),
                }
            } else {
                let file = s[..p].trim();
                DeviceSpec {
                    file: if file.is_empty() {
                        None
                    } else {
                        Some(file.to_string())
                    },
                    typ: typ.to_uppercase(),
                }
            }
        }
        None => DeviceSpec {
            file: Some(s.to_string()),
            typ: default_type(s),
        },
    }
}

/// 按扩展名推断类型；推断不出回落 `PNG`。
fn default_type(file: &str) -> String {
    let lower = file.to_lowercase();
    for (ext, typ) in [
        (".png", "PNG"),
        (".ppm", "PPM"),
        (".ps", "PS"),
        (".eps", "PS"),
        (".svg", "SVG"),
    ] {
        if lower.ends_with(ext) {
            return typ.to_string();
        }
    }
    // 疑似类型串（如 "xwin"）原样上交，由 open_driver 判定
    let t = lower.trim_start_matches(['/', '-']);
    if !t.contains('.') {
        t.to_uppercase()
    } else {
        "PNG".to_string()
    }
}

/// 缺省文件名（原版各驱动的 `DEFNAM`）。
fn default_file(typ: &str) -> String {
    match typ {
        "PNG" => "pgplot.png".to_string(),
        "PPM" => "pgplot.ppm".to_string(),
        "PS" | "CPS" => "pgplot.ps".to_string(),
        "PSP" | "CPSP" => "pgplot.ps".to_string(),
        "SVG" => "pgplot.svg".to_string(),
        _ => "pgplot.out".to_string(),
    }
}

/// 把本 crate 的设备类型登记进内核表（重复注册即覆盖）。
pub fn register_all() {
    inquire::register("PNG", "PNG format bitmap file (850x680, 85 dpi)", true);
    inquire::register("PPM", "Portable PixMap binary file (850x680, 85 dpi)", true);
    inquire::register("PS", "PostScript file, landscape orientation", true);
    inquire::register("PSP", "PostScript file, portrait orientation", true);
    inquire::register("CPS", "Colour PostScript file, landscape orientation", true);
    inquire::register("CPSP", "Colour PostScript file, portrait orientation", true);
    inquire::register(
        "SVG",
        "Scalable Vector Graphics file (850x680, 85 dpi)",
        true,
    );
}

/// 由规格串实例化驱动。
///
/// 类型名支持原版别名：`PS`/`CPS`（纵向 850×1100、横向纸张语义见
/// [`crate::ps::Orient`]——原版 `/PS` 输出横向图像于纵向纸，
/// `/PSP` 输出纵向图像于横向纸）。
pub fn open_driver(spec: &str) -> Result<Box<dyn Driver + Send>, pgpl_kern::driver::DevError> {
    use pgpl_kern::driver::DevError;
    let s = parse(spec);
    let file = s.file.clone().unwrap_or_else(|| default_file(&s.typ));
    match s.typ.as_str() {
        "PNG" => Ok(Box::new(PngDriver::new(file))),
        "PPM" => Ok(Box::new(PpmDriver::new(file))),
        "PS" => Ok(Box::new(PsDriver::new(file, Orient::Portrait, false))),
        "CPS" => Ok(Box::new(PsDriver::new(file, Orient::Portrait, true))),
        "PSP" => Ok(Box::new(PsDriver::new(file, Orient::Landscape, false))),
        "CPSP" => Ok(Box::new(PsDriver::new(file, Orient::Landscape, true))),
        "SVG" => Ok(Box::new(SvgDriver::new(file))),
        other => Err(DevError::Open(format!("unknown device type: {other}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_handles_all_forms() {
        assert_eq!(
            parse("/PNG"),
            DeviceSpec {
                file: None,
                typ: "PNG".into()
            }
        );
        assert_eq!(
            parse("plot.png/PNG"),
            DeviceSpec {
                file: Some("plot.png".into()),
                typ: "PNG".into()
            }
        );
        assert_eq!(
            parse("out/ps"),
            DeviceSpec {
                file: Some("out".into()),
                typ: "PS".into()
            }
        );
        // 扩展名推断
        assert_eq!(parse("fig.png").typ, "PNG");
        assert_eq!(parse("fig.svg").typ, "SVG");
        assert_eq!(parse("fig.ppm").typ, "PPM");
        assert_eq!(parse("report.ps").typ, "PS");
        // 无类型无扩展：按未知类型上交
        assert_eq!(parse("xwin").typ, "XWIN");
        // 目录 + 文件
        assert_eq!(
            parse("/tmp/a/b.png/PNG").file.as_deref(),
            Some("/tmp/a/b.png")
        );
    }

    #[test]
    fn open_driver_builds_right_types() {
        register_all();
        let d = open_driver("/PNG").unwrap();
        assert_eq!(d.name(), "PNG");
        assert_eq!(d.page_size(), (850, 680));
        let d = open_driver("out/PSP").unwrap();
        assert_eq!(d.name(), "PSP");
        let d = open_driver("/SVG").unwrap();
        assert_eq!(d.name(), "SVG");
        assert_eq!(d.page_size(), (850, 680));
        let e = match open_driver("/XWIN") {
            Ok(_) => panic!("未知类型应报错"),
            Err(e) => e,
        };
        assert!(e.to_string().contains("unknown device type"), "{e}");
    }

    #[test]
    fn registry_lists_types() {
        register_all();
        let n = inquire::n_devices();
        assert!(n >= 7, "应已注册 7 种文件设备: {n}");
        let names: Vec<String> = (1..=inquire::n_devices())
            .filter_map(inquire::device_at)
            .map(|d| d.typ)
            .collect();
        for t in ["PNG", "PPM", "PS", "PSP", "CPS", "CPSP", "SVG"] {
            assert!(names.iter().any(|x| x == t), "缺少 {t}: {names:?}");
        }
    }
}
