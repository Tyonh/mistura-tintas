fn main() {
    println!("cargo:rerun-if-changed=styles.css");
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=assets");
    println!("cargo:rerun-if-changed=migrations");

    topcoat::tailwind::BuildConfig::new()
        .input("styles.css")
        .render()
        .expect("compilar Tailwind CSS via topcoat");

    topcoat::icon::iconify::BuildConfig::new()
        .icon_set("lucide")
        .stage()
        .expect("preparar ícones Iconify (lucide)");
}
