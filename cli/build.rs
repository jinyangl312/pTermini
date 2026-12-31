use std::env;
use std::fs::File;
use std::io::{self, Write};
use std::path::PathBuf;

fn main() -> io::Result<()> {
    println!("cargo:rerun-if-changed=pFind.cfg");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo OUT_DIR"));
    let profile = out
        .ancestors()
        .find(|path| path.ends_with("build"))
        .and_then(|path| path.parent())
        .expect("Cargo profile directory");
    let template = profile.join("pFind.cfg");
    println!("cargo:rerun-if-changed={}", template.display());
    match File::create_new(&template) {
        Ok(mut file) => file.write_all(include_bytes!("pFind.cfg")),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists && template.is_file() => Ok(()),
        Err(error) => Err(io::Error::new(
            error.kind(),
            format!("Cannot create {}: {error}", template.display()),
        )),
    }
}
