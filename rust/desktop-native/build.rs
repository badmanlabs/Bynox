fn main() {
    #[cfg(target_os = "windows")]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/bynox.ico");
        res.set("ProductName", "Bynox");
        res.set("FileDescription", "Bynox Download Manager");
        res.set("CompanyName", "BadmanLabs");
        res.set("OriginalFilename", "Bynox.exe");
        res.set("FileVersion", "0.3.0.0");
        res.set("ProductVersion", "0.3.0.0");
        res.compile().expect("failed to embed Windows icon & resources");
    }
}
