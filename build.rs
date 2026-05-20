fn main() {
    if cfg!(target_os = "windows") {
        let mut res = winres::WindowsResource::new();
        res.set_icon("mw.ico"); // 图标

        // 详细信息
        res.set("FileDescription", "镜像一键部署工具");       // 文件描述
        res.set("ProductName", "镜像一键部署");               // 产品名称
        res.set("LegalCopyright", "Copyright 2026");          // 版权
        res.set("OriginalFilename", "deploy.exe");      // 原始文件名
        res.set("CompanyName", "云固件");                     // 公司名称

        // 版本信息（必须为 4 个 u16 值）
        res.set_version_info(
            winres::VersionInfo::PRODUCTVERSION,
            0x0001_0000_0001_0000_u64, // 1.0.0.0 的高低位表示
        );
        // 或者单独设置文件版本、产品版本
        // res.set("FileVersion", "1.0.0.0");
        // res.set("ProductVersion", "1.0.0.0");

        res.compile().unwrap();
    }
}