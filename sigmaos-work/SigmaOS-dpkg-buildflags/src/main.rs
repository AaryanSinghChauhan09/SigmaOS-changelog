use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;

fn main() {
    let mut it = std::env::args_os();
    let prog: OsString = it
        .next()
        .unwrap_or_else(|| OsString::from("dpkg-buildflags"));
    let mut args: Vec<Vec<u8>> = vec![prog.as_bytes().to_vec()];
    args.extend(it.map(|a| a.as_bytes().to_vec()));
    std::process::exit(sigmaos_dpkg_buildflags::run(&args));
}
