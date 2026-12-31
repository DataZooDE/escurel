fn main() {
    println!("cargo:rerun-if-changed=ui");
    println!("cargo:rerun-if-changed=mobile-version.properties");

    let mut version_name = String::new();
    let mut build_number = String::new();
    if let Ok(contents) = std::fs::read_to_string("mobile-version.properties") {
        for raw in contents.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                match k.trim() {
                    "versionName" => version_name = v.trim().to_owned(),
                    "versionCode" => build_number = v.trim().to_owned(),
                    _ => {}
                }
            }
        }
    }
    if !version_name.is_empty() {
        println!("cargo:rustc-env=ESCUREL_APP_VERSION={version_name}");
    }
    if !build_number.is_empty() {
        println!("cargo:rustc-env=ESCUREL_BUILD_NUMBER={build_number}");
    }

    tauri_build::build();
}
