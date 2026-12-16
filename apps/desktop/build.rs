//! Incrusta el icono de la aplicación en el ejecutable de Windows.

fn main() {
    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/app.ico");
        resource.set("ProductName", "UPR Proxy");
        resource.set(
            "FileDescription",
            "Proxy local para la red de la Universidad de Pinar del Río",
        );
        resource.set("CompanyName", "storm2801");
        resource.set("LegalCopyright", "UPR Proxy · idea y desarrollo @storm2801");
        resource
            .compile()
            .expect("no se pudo incrustar el icono en el ejecutable");
    }
}
