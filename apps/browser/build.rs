use std::{env, fs, path::Path, process::Command};

fn collect(dir: &Path, base: &Path, out: &mut String) {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .expect("先运行 pnpm --dir ui build")
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            collect(&path, base, out);
        } else {
            let route = format!(
                "/{}",
                path.strip_prefix(base)
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .replace('\\', "/")
            );
            let full = path.canonicalize().unwrap();
            out.push_str(&format!(
                "({route:?}, include_bytes!({:?})),\n",
                full.to_str().unwrap()
            ));
        }
    }
}

fn main() {
    println!("cargo:rerun-if-changed=../../assets/lightwindow.ico");
    println!("cargo:rerun-if-changed=../../assets/lightwindow-private.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let out = env::var("OUT_DIR").unwrap();
        let icon = Path::new("../../assets/lightwindow.ico")
            .canonicalize()
            .unwrap()
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .replace('\\', "/");
        let version = env::var("CARGO_PKG_VERSION").unwrap();
        let private_icon = Path::new("../../assets/lightwindow-private.ico")
            .canonicalize()
            .unwrap()
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .replace('\\', "/");
        let numeric = version.replace('.', ",") + ",0";
        let script = format!(
            r#"#pragma code_page(65001)
101 ICON "{icon}"
102 ICON "{private_icon}"
1 VERSIONINFO
FILEVERSION {numeric}
PRODUCTVERSION {numeric}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904B0"
  BEGIN
   VALUE "FileDescription", "LightWindow\0"
   VALUE "ProductName", "LightWindow\0"
   VALUE "InternalName", "LightWindow\0"
   VALUE "OriginalFilename", "LightWindow.exe\0"
   VALUE "FileVersion", "{version}\0"
   VALUE "ProductVersion", "{version}\0"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x0409, 1200
 END
END
"#
        );
        let rc = Path::new(&out).join("lightwindow.rc");
        let resource = Path::new(&out).join("lightwindow.res");
        fs::write(&rc, script).unwrap();
        let sdk = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
        let mut compilers: Vec<_> = fs::read_dir(sdk)
            .into_iter()
            .flatten()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path().join("x64/rc.exe"))
            .filter(|path| path.is_file())
            .collect();
        compilers.sort();
        let compiler = compilers
            .last()
            .expect("需要 Windows SDK Resource Compiler (rc.exe)");
        let status = Command::new(compiler)
            .arg("/nologo")
            .arg("/fo")
            .arg(&resource)
            .arg(&rc)
            .status()
            .expect("无法运行 rc.exe");
        assert!(status.success(), "LightWindow 图标资源编译失败");
        println!("cargo:rustc-link-arg={}", resource.display());
    }
    let dist = Path::new("../../ui/dist");
    println!("cargo:rerun-if-changed=../../ui/dist");
    println!("cargo:rerun-if-changed=../../fixtures/websites");
    let mut data = "pub static UI_ASSETS: &[(&str, &[u8])] = &[\n".to_owned();
    collect(dist, dist, &mut data);
    data.push_str("];\n");
    fs::write(
        Path::new(&env::var("OUT_DIR").unwrap()).join("ui_assets.rs"),
        data,
    )
    .unwrap();
}
