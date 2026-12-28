//! Embed the same striped disc as in the tab bar, with no external artwork.
use std::{env, fs, path::PathBuf, process::Command};

fn resource(out: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(32u32.to_le_bytes());
    for n in [
        0xffff,
        kind,
        0xffff,
        id,
        0,
        0,
        if kind == 0 { 0 } else { 0x1030 },
        0,
        0,
        0,
        0,
        0,
    ] {
        out.extend(n.to_le_bytes());
    }
    out.extend(data);
    while out.len() % 4 != 0 {
        out.push(0)
    }
}

fn icon(size: u32) -> Vec<u8> {
    // Windows DIB, bottom up, with alpha and an empty AND mask.
    let mut data = Vec::new();
    for n in [40, size, 2 * size, 0x200001, 0, 4 * size * size, 0, 0, 0, 0] {
        data.extend(n.to_le_bytes())
    }
    for row in 0..size {
        for col in 0..size {
            let x = (col as f32 + 0.5) * 24. / size as f32 - 12.;
            let y = 12. - (row as f32 + 0.5) * 24. / size as f32;
            let d = x.hypot(y);
            let u = 0.848 * x + 0.53 * y;
            let gap = [-7., -1.5, 4.].iter().any(|v| (u - v).abs() < 1.);
            let l = if gap || d > 10.8 { 18 } else { 252 };
            let alpha = ((11.9 - d) * size as f32 / 24. + 0.5).clamp(0., 1.);
            data.extend([l, l, l, (255. * alpha) as u8]);
        }
    }
    data.resize(data.len() + (size.div_ceil(32) * 4 * size) as usize, 0);
    data
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-check-cfg=cfg(mono_portrait)");
    println!("cargo:rerun-if-changed=ui");
    if std::path::Path::new("ui/portrait.b64").is_file() {
        println!("cargo:rustc-cfg=mono_portrait");
    }
    let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let mut res = Vec::new();
    resource(&mut res, 0, 0, &[]);
    let mut group = vec![0, 0, 1, 0, 3, 0];
    for (id, size) in [(1u16, 16), (2, 32), (3, 64)] {
        let data = icon(size);
        resource(&mut res, 3, id, &data);
        group.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        group.extend((data.len() as u32).to_le_bytes());
        group.extend(id.to_le_bytes());
    }
    resource(&mut res, 14, 1, &group);
    let mut file = dir.join("mono.res");
    fs::write(&file, res).unwrap();
    if env::var("CARGO_CFG_TARGET_ENV").unwrap() == "gnu" {
        let obj = dir.join("mono.o");
        let ok = Command::new("windres")
            .args(["-J", "res", "-O", "coff"])
            .arg(&file)
            .arg(&obj)
            .status();
        if !ok.is_ok_and(|s| s.success()) {
            println!("cargo:warning=windres not found, using default application icon");
            return;
        }
        file = obj;
    }
    println!("cargo:rustc-link-arg={}", file.display());
}
