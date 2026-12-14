fn main() {
    println!("cargo:rerun-if-changed=../ai-memory-desktop/icons/icon.ico");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        let mut res = tauri_winres::WindowsResource::new();
        res.set_icon_with_id("../ai-memory-desktop/icons/icon.ico", "1");
        res.set("ProductName", "ai-memory");
        res.set("FileDescription", "ai-memory Windows 桌面控制台与托盘守护");
        res.set("OriginalFilename", "ai-memory-windows.exe");
        res.compile().expect("compile Windows icon and version resource");
    }
}
