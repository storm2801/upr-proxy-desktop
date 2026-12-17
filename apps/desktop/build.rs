//! Incrusta el icono de la aplicación en el ejecutable de Windows y compila la
//! interfaz Slint.

fn main() {
    slint_build::compile("ui/app.slint").expect("no se pudo compilar la interfaz Slint");

    #[cfg(windows)]
    {
        // Slint y tokio usan bastante pila en algunos equipos con x86.
        println!("cargo:rustc-link-arg=/STACK:8000000");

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
            .expect("no se pudo incrustar el icono del ejecutable");
    }
}
