#![forbid(unsafe_code)]
//! dpkg-buildflags — Rust port of the dpkg 1.22.6 perl tool.
//!
//! Ports /usr/bin/dpkg-buildflags plus the perl modules it pulls in:
//! Dpkg::BuildFlags, Dpkg::BuildOptions, Dpkg::BuildEnv, Dpkg::Vendor
//! (+ Debian/Ubuntu/Devuan/Default vendor classes), Dpkg::Arch,
//! Dpkg::ErrorHandling, Dpkg::Control::HashCore and the Debian changelog
//! parser subset needed by the Ubuntu vendor hook.

use regex::bytes::Regex;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::ffi::OsStr;
use std::io::{self, IsTerminal, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::Command;
use std::sync::LazyLock;

// ---------------------------------------------------------------------------
// small helpers
// ---------------------------------------------------------------------------

fn os_bytes(s: &OsStr) -> &[u8] {
    s.as_bytes()
}

fn env_var(name: &[u8]) -> Option<Vec<u8>> {
    env_os(name)
}

fn env_is_some(name: &str) -> bool {
    std::env::var_os(name).is_some()
}

/// perl truthiness for a byte string: undef/""/"0" are false.
fn perl_true(v: Option<&[u8]>) -> bool {
    match v {
        None => false,
        Some(b) => !(b.is_empty() || b == b"0"),
    }
}

/// perl `||` fallback on raw env values.
fn perl_or<'a>(v: Option<&'a [u8]>, default: &'a [u8]) -> &'a [u8] {
    match v {
        Some(b) if perl_true(Some(b)) => b,
        _ => default,
    }
}

/// perl split /\s+/ — leading empty field kept (matches perl), interior
/// kept, trailing empties removed.
fn perl_split_ws(s: &[u8]) -> Vec<Vec<u8>> {
    let is_ws = |c: u8| matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r');
    let mut out = Vec::new();
    let mut i = 0usize;
    let n = s.len();
    while i < n {
        while i < n && is_ws(s[i]) {
            i += 1;
        }
        if i >= n {
            break;
        }
        let start = i;
        while i < n && !is_ws(s[i]) {
            i += 1;
        }
        out.push(s[start..i].to_vec());
    }
    // perl split /\s+/ on leading whitespace yields a leading "" field.
    if !s.is_empty() && is_ws(s[0]) {
        out.insert(0, Vec::new());
    }
    out
}

/// perl `split ' '` — awk-style: strips leading/trailing whitespace, splits
/// on runs of whitespace, never yields empty fields.
fn perl_split_space(s: &[u8]) -> Vec<Vec<u8>> {
    perl_split_ws(s)
        .into_iter()
        .filter(|f| !f.is_empty())
        .collect()
}

/// perl split /,/ — keeps interior empties, drops trailing empties.
fn perl_split_comma(s: &[u8]) -> Vec<Vec<u8>> {
    if s.is_empty() {
        return Vec::new();
    }
    let mut fields: Vec<Vec<u8>> = s.split(|&c| c == b',').map(|f| f.to_vec()).collect();
    while fields.last().map(|f| f.is_empty()).unwrap_or(false) {
        fields.pop();
    }
    fields
}

fn chomp_one(s: &mut Vec<u8>) {
    // perl chomp with $/="\n" removes a single trailing "\n" only.
    if s.last() == Some(&b'\n') {
        s.pop();
    }
}

// ---------------------------------------------------------------------------
// Ctx — process state: progname, $!, last child status, warning dedup
// ---------------------------------------------------------------------------

pub struct Ctx {
    progname: Vec<u8>, // basename of argv0 (Dpkg::PROGNAME)
    bang: i32,         // last $! errno
    child_status: i32, // last qx $? (raw wait status)
    warned: HashSet<Vec<u8>>,
    color: Option<bool>,
    reports: u32,
}

impl Ctx {
    pub fn new(argv0: &[u8]) -> Self {
        let base = argv0.rsplit(|&c| c == b'/').next().unwrap_or(argv0);
        Self {
            progname: base.to_vec(),
            bang: 0,
            child_status: 0,
            warned: HashSet::new(),
            color: None,
            reports: 0,
        }
    }

    fn set_bang(&mut self, e: &io::Error) {
        self.bang = e.raw_os_error().unwrap_or(0);
    }

    /// perl die exit status: $?>>8 if set, else $!, else 255.
    fn die_code(&self) -> i32 {
        if self.child_status != 0 {
            self.child_status >> 8
        } else if self.bang != 0 {
            self.bang
        } else {
            255
        }
    }

    fn use_color(&mut self) -> bool {
        if let Some(c) = self.color {
            return c;
        }
        let mode = env_var(b"DPKG_COLORS").unwrap_or_else(|| b"auto".to_vec());
        let c = if mode == b"always" {
            true
        } else if mode == b"auto" {
            // perl `-t STDOUT || -t STDERR`: the failed ioctl leaves $!=ENOTTY.
            if !io::stdout().is_terminal() {
                self.bang = 25;
            }
            io::stdout().is_terminal() || io::stderr().is_terminal()
        } else {
            false
        };
        self.color = Some(c);
        c
    }

    fn ansi(&self, attrs: &str, text: &[u8]) -> Vec<u8> {
        // Term::ANSIColor::colored: "\e[<attrs>m$text\e[0m"
        let mut v = Vec::new();
        v.extend_from_slice(b"\x1b[");
        v.extend_from_slice(attrs.as_bytes());
        v.extend_from_slice(b"m");
        v.extend_from_slice(text);
        v.extend_from_slice(b"\x1b[0m");
        v
    }

    /// report($type, $msg) → "PROG: name: msg\n" (colors if enabled).
    fn report(&mut self, name: &str, color: &str, msg: &[u8]) -> Vec<u8> {
        self.reports += 1;
        let colored = self.use_color();
        let mut v = Vec::new();
        if colored {
            let mut p = self.progname.clone();
            p.extend_from_slice(b": ");
            v.extend_from_slice(&self.ansi("1", &p));
            v.extend_from_slice(&self.ansi(color, name.as_bytes()));
        } else {
            v.extend_from_slice(&self.progname);
            v.extend_from_slice(b": ");
            v.extend_from_slice(name.as_bytes());
        }
        v.extend_from_slice(b": ");
        v.extend_from_slice(msg);
        v.push(b'\n');
        v
    }

    fn status(&mut self, msg: &[u8]) {
        let r = self.report("status", "0", msg);
        let _ = io::stdout().write_all(&r);
    }
    fn warning(&mut self, msg: &[u8]) {
        let r = self.report("warning", "1;33", msg);
        let _ = io::stderr().write_all(&r);
    }
    fn error_report(&mut self, msg: &[u8]) -> Vec<u8> {
        self.report("error", "1;31", msg)
    }
    /// perl runtime warning: "MSG at FILE line N." — deduplicated per
    /// unique message (perl warns once per unique warning).
    fn perl_warn(&mut self, msg: &[u8]) {
        if self.warned.insert(msg.to_vec()) {
            let mut v = msg.to_vec();
            v.push(b'\n');
            let _ = io::stderr().write_all(&v);
        }
    }

    /// Dpkg::ErrorHandling::error — die with report, exit per die rules.
    fn error_die(&mut self, msg: &[u8]) -> ! {
        let r = self.error_report(msg);
        let _ = io::stderr().write_all(&r);
        std::process::exit(self.die_code());
    }

    /// syserr($msg) — appends ": $!" then dies.
    fn syserr(&mut self, msg: &[u8]) -> ! {
        let mut m = msg.to_vec();
        m.extend_from_slice(b": ");
        m.extend_from_slice(errno_str(self.bang).as_bytes());
        self.error_die(&m);
    }

    /// usageerr — error report + blank + help hint, exit 2.
    fn usageerr(&mut self, msg: &[u8]) -> ! {
        let r = self.error_report(msg);
        let _ = io::stderr().write_all(&r);
        let _ = io::stderr().write_all(b"\nUse --help for program usage information.\n");
        std::process::exit(2);
    }
}

fn errno_str(errno: i32) -> String {
    if errno == 0 {
        return String::new();
    }
    io::Error::from_raw_os_error(errno).to_string()
}

fn print_out(bytes: &[u8]) {
    let _ = io::stdout().write_all(bytes);
}

// ---------------------------------------------------------------------------
// Dpkg::BuildEnv — accessed env var tracking
// ---------------------------------------------------------------------------

#[derive(Default)]
pub struct BuildEnv {
    accessed: BTreeSet<Vec<u8>>,
}

impl BuildEnv {
    fn has(&mut self, name: &[u8]) -> bool {
        self.accessed.insert(name.to_vec());
        env_os(name).is_some()
    }
    fn get(&mut self, name: &[u8]) -> Option<Vec<u8>> {
        self.accessed.insert(name.to_vec());
        env_os(name)
    }
    fn list_accessed(&self) -> Vec<Vec<u8>> {
        self.accessed.iter().cloned().collect()
    }
}

fn env_os(name: &[u8]) -> Option<Vec<u8>> {
    std::env::var_os(OsStr::from_bytes(name)).map(|v| os_bytes(&v).to_vec())
}

// ---------------------------------------------------------------------------
// Dpkg::Arch — tuple tables + arch queries
// ---------------------------------------------------------------------------

struct ArchTables {
    cpu: Vec<String>,                  // @cpu order
    cputable: HashMap<String, String>, // cpu -> gnu cpu name
    cpu_re: HashMap<String, String>,   // cpu -> regex source
    cpubits: HashMap<String, String>,
    cpuendian: HashMap<String, String>,
    os: Vec<String>,
    ostable: HashMap<String, String>, // os-tuple-name -> gnu os name
    os_re: HashMap<String, String>,
    abibits: HashMap<String, String>,
    arch_to_tuple: HashMap<String, String>, // debarch -> raw tuple string
    tuple_to_arch: HashMap<String, String>, // raw tuple -> debarch
    loaded_cpu: bool,
    loaded_os: bool,
    loaded_abi: bool,
    loaded_tuple: bool,
}

impl ArchTables {
    fn new() -> Self {
        Self {
            cpu: Vec::new(),
            cputable: HashMap::new(),
            cpu_re: HashMap::new(),
            cpubits: HashMap::new(),
            cpuendian: HashMap::new(),
            os: Vec::new(),
            ostable: HashMap::new(),
            os_re: HashMap::new(),
            abibits: HashMap::new(),
            arch_to_tuple: HashMap::new(),
            tuple_to_arch: HashMap::new(),
            loaded_cpu: false,
            loaded_os: false,
            loaded_abi: false,
            loaded_tuple: false,
        }
    }

    fn datadir() -> Vec<u8> {
        match env_var(b"DPKG_DATADIR") {
            Some(d) => d, // defined → used even if empty
            None => b"/usr/share/dpkg".to_vec(),
        }
    }

    fn table_path(&self, name: &str) -> Vec<u8> {
        let mut p = Self::datadir();
        p.push(b'/');
        p.extend_from_slice(name.as_bytes());
        p
    }

    fn load_table(&mut self, ctx: &mut Ctx, name: &str, kind: u8) {
        let loaded = match kind {
            0 => self.loaded_cpu,
            1 => self.loaded_os,
            2 => self.loaded_abi,
            _ => self.loaded_tuple,
        };
        if loaded {
            return;
        }
        let path = self.table_path(name);
        let data = match std::fs::read(Path::new(OsStr::from_bytes(&path))) {
            Ok(d) => d,
            Err(e) => {
                ctx.set_bang(&e);
                let mut m = b"cannot open ".to_vec();
                m.extend_from_slice(name.as_bytes());
                ctx.syserr(&m);
            }
        };
        for line in data.split(|&c| c == b'\n') {
            let line = if line.last() == Some(&b'\r') {
                &line[..line.len() - 1]
            } else {
                line
            };
            if line.starts_with(b"#") {
                continue;
            }
            let fields: Vec<&[u8]> = line
                .split(|&c| c == b' ' || c == b'\t')
                .filter(|f| !f.is_empty())
                .collect();
            match kind {
                0 => {
                    // cputable: name gnu re bits endian (5+ fields)
                    if fields.len() >= 5 {
                        let cpu = String::from_utf8_lossy(fields[0]).into_owned();
                        self.cputable
                            .insert(cpu.clone(), String::from_utf8_lossy(fields[1]).into_owned());
                        self.cpu_re
                            .insert(cpu.clone(), String::from_utf8_lossy(fields[2]).into_owned());
                        self.cpubits
                            .insert(cpu.clone(), String::from_utf8_lossy(fields[3]).into_owned());
                        self.cpuendian
                            .insert(cpu.clone(), String::from_utf8_lossy(fields[4]).into_owned());
                        self.cpu.push(cpu);
                    }
                }
                1 => {
                    // ostable: name gnu re (3+ fields)
                    if fields.len() >= 3 {
                        let os = String::from_utf8_lossy(fields[0]).into_owned();
                        self.ostable
                            .insert(os.clone(), String::from_utf8_lossy(fields[1]).into_owned());
                        self.os_re
                            .insert(os.clone(), String::from_utf8_lossy(fields[2]).into_owned());
                        self.os.push(os);
                    }
                }
                2 => {
                    if fields.len() >= 2 {
                        self.abibits.insert(
                            String::from_utf8_lossy(fields[0]).into_owned(),
                            String::from_utf8_lossy(fields[1]).into_owned(),
                        );
                    }
                }
                _ => {
                    if fields.len() >= 2 {
                        let debtuple = String::from_utf8_lossy(fields[0]).into_owned();
                        let debarch = String::from_utf8_lossy(fields[1]).into_owned();
                        if debtuple.contains("<cpu>") {
                            for c in self.cpu.clone() {
                                let dt = debtuple.replace("<cpu>", &c);
                                let da = debarch.replace("<cpu>", &c);
                                if !self.arch_to_tuple.contains_key(&da)
                                    && !self.tuple_to_arch.contains_key(&dt)
                                {
                                    self.arch_to_tuple.insert(da.clone(), dt.clone());
                                    self.tuple_to_arch.insert(dt, da);
                                }
                            }
                        } else {
                            self.arch_to_tuple.insert(debarch.clone(), debtuple.clone());
                            self.tuple_to_arch.insert(debtuple, debarch);
                        }
                    }
                }
            }
        }
        match kind {
            0 => self.loaded_cpu = true,
            1 => self.loaded_os = true,
            2 => self.loaded_abi = true,
            _ => self.loaded_tuple = true,
        }
    }

    fn load_cputable(&mut self, ctx: &mut Ctx) {
        self.load_table(ctx, "cputable", 0);
    }
    fn load_ostable(&mut self, ctx: &mut Ctx) {
        self.load_table(ctx, "ostable", 1);
    }
    fn load_abitable(&mut self, ctx: &mut Ctx) {
        self.load_table(ctx, "abitable", 2);
    }
    fn load_tupletable(&mut self, ctx: &mut Ctx) {
        if self.loaded_tuple {
            return;
        }
        self.load_cputable(ctx);
        self.load_table(ctx, "tupletable", 3);
    }

    /// debarch_to_debtuple → (abi, libc, os, cpu) each Option (undef-able).
    fn debarch_to_debtuple(&mut self, ctx: &mut Ctx, arch: &[u8]) -> [Option<Vec<u8>>; 4] {
        self.load_tupletable(ctx);
        let mut a = arch.to_vec();
        // /^linux-([^-]*)/ — strip "linux-" prefix + capture up to next '-'
        if a.starts_with(b"linux-") {
            let rest = &a[6..];
            let end = rest.iter().position(|&c| c == b'-').unwrap_or(rest.len());
            a = rest[..end].to_vec();
        }
        let key = String::from_utf8_lossy(&a).into_owned();
        match self.arch_to_tuple.get(&key) {
            Some(t) => {
                // split /-/, 4
                let parts: Vec<Vec<u8>> = {
                    let mut v: Vec<Vec<u8>> = Vec::new();
                    let mut start = 0usize;
                    let bytes = t.as_bytes();
                    for _ in 0..3 {
                        if let Some(pos) = bytes[start..].iter().position(|&c| c == b'-') {
                            v.push(bytes[start..start + pos].to_vec());
                            start += pos + 1;
                        } else {
                            break;
                        }
                    }
                    v.push(bytes[start.min(bytes.len())..].to_vec());
                    v
                };
                // perl split with limit 4: if fewer than 4 fields, missing → undef
                let get = |i: usize| parts.get(i).cloned();
                [get(0), get(1), get(2), get(3)]
            }
            None => [None, None, None, None],
        }
    }

    /// debtuple_to_debarch — args are the 4 tuple fields (undef → None).
    fn debtuple_to_debarch(
        &mut self,
        ctx: &mut Ctx,
        fields: &[Option<Vec<u8>>],
    ) -> Option<Vec<u8>> {
        self.load_tupletable(ctx);
        if fields.iter().take(4).any(|f| f.is_none()) || fields.len() < 4 {
            return None;
        }
        let mut key = Vec::new();
        for (i, f) in fields.iter().take(4).enumerate() {
            if i > 0 {
                key.push(b'-');
            }
            key.extend_from_slice(f.as_ref().unwrap());
        }
        self.tuple_to_arch
            .get(&String::from_utf8_lossy(&key).into_owned())
            .cloned()
            .map(|s| s.into_bytes())
    }

    /// debarch_to_abiattrs → (abi_bits, cpuendian) each Option.
    fn debarch_to_abiattrs(
        &mut self,
        ctx: &mut Ctx,
        arch: &[u8],
    ) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
        let t = self.debarch_to_debtuple(ctx, arch);
        match &t[3] {
            Some(cpu) => {
                self.load_abitable(ctx);
                self.load_cputable(ctx);
                let cpu_s = String::from_utf8_lossy(cpu).into_owned();
                let abi = t[0]
                    .as_ref()
                    .map(|a| String::from_utf8_lossy(a).into_owned());
                let bits = abi
                    .as_ref()
                    .and_then(|a| self.abibits.get(a).cloned())
                    .or_else(|| self.cpubits.get(&cpu_s).cloned());
                let endian = self.cpuendian.get(&cpu_s).cloned();
                (bits.map(|s| s.into_bytes()), endian.map(|s| s.into_bytes()))
            }
            None => (None, None),
        }
    }

    /// debarch_eq($a,$b): string eq or 4-tuple compare.
    fn debarch_eq(&mut self, ctx: &mut Ctx, a: &[u8], b: &[u8]) -> bool {
        if a == b {
            return true;
        }
        let ta = self.debarch_to_debtuple(ctx, a);
        let tb = self.debarch_to_debtuple(ctx, b);
        let full = |t: &[Option<Vec<u8>>; 4]| t.iter().all(|f| f.is_some());
        if !full(&ta) || !full(&tb) {
            return false;
        }
        (0..4).all(|i| ta[i].as_ref().unwrap() == tb[i].as_ref().unwrap())
    }
}

struct Arch {
    tables: ArchTables,
    host_arch: Option<Vec<u8>>,
    host_gnu_type: HashMap<Vec<u8>, Vec<u8>>, // keyed by CC value
    build_arch: Option<Vec<u8>>,
}

impl Arch {
    fn new() -> Self {
        Self {
            tables: ArchTables::new(),
            host_arch: None,
            host_gnu_type: HashMap::new(),
            build_arch: None,
        }
    }

    fn qx_sh(ctx: &mut Ctx, cmdline: &[u8]) -> (Vec<u8>, i32) {
        // perl qx: /bin/sh -c 'cmdline'
        match Command::new("sh")
            .arg("-c")
            .arg(OsStr::from_bytes(cmdline))
            .output()
        {
            Ok(o) => {
                let status = o.status;
                // perl $? is wait(2) status: exit<<8 | signal-in-low-bits
                let wait = match status.code() {
                    Some(c) => (c.max(0) & 0xff) << 8,
                    None => status.signal().unwrap_or(0),
                };
                (o.stdout, wait)
            }
            Err(e) => {
                ctx.set_bang(&e);
                (Vec::new(), 127 << 8)
            }
        }
    }

    fn get_raw_build_arch(&mut self, ctx: &mut Ctx, env: &mut BuildEnv) -> Vec<u8> {
        let _ = env;
        if let Some(a) = &self.build_arch {
            return a.clone();
        }
        let (out, wait) = Self::qx_sh(ctx, b"dpkg --print-architecture");
        ctx.child_status = wait;
        if wait >> 8 != 0 {
            // syserr('dpkg --print-architecture failed')
            let mut m = b"dpkg --print-architecture failed: ".to_vec();
            m.extend_from_slice(errno_str(ctx.bang).as_bytes());
            ctx.error_die(&m);
        }
        let mut s = out;
        chomp_one(&mut s);
        self.build_arch = Some(s.clone());
        s
    }

    fn get_host_gnu_type(&mut self, ctx: &mut Ctx) -> Vec<u8> {
        let cc = perl_or(env_var(b"CC").as_deref(), b"gcc").to_vec();
        if let Some(v) = self.host_gnu_type.get(&cc) {
            return v.clone();
        }
        let mut cmdline = cc.clone();
        cmdline.extend_from_slice(b" -dumpmachine");
        let (out, wait) = Self::qx_sh(ctx, &cmdline);
        ctx.child_status = wait;
        let val = if wait >> 8 != 0 {
            Vec::new()
        } else {
            let mut s = out;
            chomp_one(&mut s);
            s
        };
        self.host_gnu_type.insert(cc, val.clone());
        val
    }

    /// gnutriplet_to_debtuple → Vec<Option<Vec<u8>>> (2-4 elems).
    fn gnutriplet_to_debtuple(&mut self, ctx: &mut Ctx, gnu: &[u8]) -> Vec<Option<Vec<u8>>> {
        // split /-/, 2 → cpu, os
        let mut it = gnu.splitn(2, |&c| c == b'-');
        let gnu_cpu = it.next().unwrap_or(b"");
        let gnu_os = it.next();
        let gnu_os = match gnu_os {
            Some(o) => o,
            None => return Vec::new(),
        };
        if gnu_os.is_empty() && !gnu.contains(&b'-') {
            // split gave no second part — handled above; empty os still "defined"
        }
        self.tables.load_cputable(ctx);
        self.tables.load_ostable(ctx);
        // cpu match: $gnu_cpu =~ /^$cputable_re{$_cpu}$/ in @cpu order
        let mut cpu: Option<String> = None;
        for c in self.tables.cpu.clone() {
            let re_src = match self.tables.cpu_re.get(&c) {
                Some(r) => r.clone(),
                None => continue,
            };
            // perl: /^$re$/ — the table stores a regex source; wrap as-is
            let full = format!("^{}$", re_src);
            if let Ok(re) = Regex::new(&full) {
                if re.is_match(gnu_cpu) {
                    cpu = Some(c);
                    break;
                }
            }
        }
        let mut os: Option<String> = None;
        for o in self.tables.os.clone() {
            let re_src = match self.tables.os_re.get(&o) {
                Some(r) => r.clone(),
                None => continue,
            };
            let full = format!("^(?:.*-)?{}$", re_src);
            if let Ok(re) = Regex::new(&full) {
                if re.is_match(gnu_os) {
                    os = Some(o);
                    break;
                }
            }
        }
        let (cpu, os) = match (cpu, os) {
            (Some(c), Some(o)) => (c, o),
            _ => return Vec::new(),
        };
        // (split(/-/, $os, 3), $cpu)
        let os_parts: Vec<Vec<u8>> = {
            let bytes = os.as_bytes();
            let mut v = Vec::new();
            let mut start = 0usize;
            for _ in 0..2 {
                match bytes[start..].iter().position(|&c| c == b'-') {
                    Some(p) => {
                        v.push(bytes[start..start + p].to_vec());
                        start += p + 1;
                    }
                    None => break,
                }
            }
            v.push(bytes[start.min(bytes.len())..].to_vec());
            v
        };
        let mut out: Vec<Option<Vec<u8>>> = os_parts.into_iter().map(Some).collect();
        out.push(Some(cpu.into_bytes()));
        out
    }

    fn get_raw_host_arch(&mut self, ctx: &mut Ctx, env: &mut BuildEnv) -> Vec<u8> {
        let _ = env;
        if let Some(a) = &self.host_arch {
            return a.clone();
        }
        let gnu = self.get_host_gnu_type(ctx);
        let mut host_arch: Option<Vec<u8>> = None;
        if gnu.is_empty() {
            ctx.warning(
                b"cannot determine CC system type, falling back to default (native compilation)",
            );
        } else {
            let tuple = self.gnutriplet_to_debtuple(ctx, &gnu);
            host_arch = self.tables.debtuple_to_debarch(ctx, &tuple);
            if host_arch.is_some() {
                // set_host_gnu_type(debtuple_to_gnutriplet(...)) — no
                // observable effect for buildflags; skip.
            } else {
                let mut m = b"unknown CC system type ".to_vec();
                m.extend_from_slice(&gnu);
                m.extend_from_slice(b", falling back to default (native compilation)");
                ctx.warning(&m);
                // set_host_gnu_type('')
                let cc = perl_or(env_var(b"CC").as_deref(), b"gcc").to_vec();
                self.host_gnu_type.insert(cc, Vec::new());
            }
        }
        if host_arch.is_none() {
            host_arch = Some(self.get_raw_build_arch(ctx, env));
        }
        self.host_arch = host_arch.clone();
        host_arch.unwrap()
    }

    fn get_host_arch(&mut self, ctx: &mut Ctx, env: &mut BuildEnv) -> Vec<u8> {
        match env.get(b"DEB_HOST_ARCH") {
            Some(v) if perl_true(Some(&v)) => v,
            _ => self.get_raw_host_arch(ctx, env),
        }
    }
}

// ---------------------------------------------------------------------------
// Dpkg::Control::HashCore — vendor file parser (fields lc'd on store)
// ---------------------------------------------------------------------------

struct ControlFields {
    // lc(field name) -> value (last wins; duplicates fatal)
    fields: HashMap<Vec<u8>, Vec<u8>>,
    order: Vec<Vec<u8>>,
}

impl ControlFields {
    fn get(&self, name: &str) -> Option<&[u8]> {
        self.fields
            .get(name.as_bytes().to_ascii_lowercase().as_slice())
            .map(|v| v.as_slice())
    }
}

static RE_FIELD_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?-u)^([^\s:]+?)\s*:\s*(.*)$").unwrap());
static RE_CONT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?-u)^\s(\s*\S.*)$").unwrap());
static RE_DOTS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?-u)^\.+$").unwrap());
static RE_PGP_MSG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?-u)^-----BEGIN PGP SIGNED MESSAGE-----[\r\t ]*$").unwrap());

/// parse($fh) — returns Some(fields) if a field was seen; dies on errors.
/// `desc` is the filename for messages. `data` is whole-file bytes; perl
/// reads line-by-line so we emulate with an index.
fn control_parse(
    ctx: &mut Ctx,
    data: &[u8],
    desc: &[u8],
    is_dir_read_fail: bool,
) -> Option<ControlFields> {
    let mut cf: Option<ControlFields> = None;
    let mut cur_field: Option<Vec<u8>> = None; // lc name
    let mut paraborder = true;

    // perl while(<$fh>) — for a directory, first readline fails EISDIR.
    let lines: Vec<&[u8]> = if is_dir_read_fail {
        Vec::new()
    } else {
        data.split(|&c| c == b'\n').collect()
    };
    // trailing element after last \n is "" — perl <$fh> won't yield it.
    let nlines = if data.ends_with(b"\n") || data.is_empty() {
        lines.len().saturating_sub(1)
    } else {
        lines.len()
    };

    let mut li = 0usize;
    while li < nlines {
        let raw = lines[li];
        li += 1;
        let mut line = raw.to_vec();
        chomp_one(&mut line);
        let armor = line.clone();
        // s/\s+$//
        while line
            .last()
            .map(|c| matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r'))
            .unwrap_or(false)
        {
            line.pop();
        }
        if line.is_empty() && paraborder {
            continue;
        }
        let lead = line.first().copied().unwrap_or(0);
        if lead == b'#' {
            continue;
        }
        paraborder = false;

        // field?  split /\s*:\s*/, $_, 2 then name =~ /^\S+?$/
        let is_field = if let Some(caps) = RE_FIELD_NAME.captures(&line) {
            let name = &caps[1];
            // name must be \S+ (no whitespace) — regex [^\s:]+? ensures
            let _value = caps.get(2).map(|m| m.as_bytes()).unwrap_or(b"");
            if lead == b'-' {
                let mut m = b"syntax error in ".to_vec();
                m.extend_from_slice(desc);
                m.extend_from_slice(b" at line ");
                m.extend_from_slice(li.to_string().as_bytes());
                m.extend_from_slice(b": field cannot start with a hyphen");
                ctx.error_die(&m);
            }
            let lcname = name.to_ascii_lowercase();
            let f = cf.get_or_insert_with(|| ControlFields {
                fields: HashMap::new(),
                order: Vec::new(),
            });
            if f.fields.contains_key(&lcname) {
                // allow_duplicate=0 → parse_error 'duplicate field %s found'
                let mut m = b"syntax error in ".to_vec();
                m.extend_from_slice(desc);
                m.extend_from_slice(b" at line ");
                m.extend_from_slice(li.to_string().as_bytes());
                m.extend_from_slice(b": duplicate field ");
                m.extend_from_slice(name);
                m.extend_from_slice(b" found");
                ctx.error_die(&m);
            }
            f.fields.insert(lcname.clone(), _value.to_vec());
            f.order.push(lcname.clone());
            cur_field = Some(lcname);
            true
        } else {
            false
        };
        if is_field {
            continue;
        }
        if let Some(caps) = RE_CONT.captures(&line) {
            let mut l = caps[1].to_vec();
            if RE_DOTS.is_match(&l) {
                l.remove(0);
            }
            match &cur_field {
                None => {
                    let mut m = b"syntax error in ".to_vec();
                    m.extend_from_slice(desc);
                    m.extend_from_slice(b" at line ");
                    m.extend_from_slice(li.to_string().as_bytes());
                    m.extend_from_slice(b": continued value line not in field");
                    ctx.error_die(&m);
                }
                Some(name) => {
                    let f = cf.as_mut().unwrap();
                    let v = f.fields.get_mut(name).unwrap();
                    v.push(b'\n');
                    v.extend_from_slice(&l);
                }
            }
            continue;
        }
        if line.is_empty() {
            break; // stanza finished
        }
        if RE_PGP_MSG.is_match(&armor) {
            // allow_pgp=0 → parse_error 'OpenPGP signature not allowed here'
            let mut m = b"syntax error in ".to_vec();
            m.extend_from_slice(desc);
            m.extend_from_slice(b" at line ");
            m.extend_from_slice(li.to_string().as_bytes());
            m.extend_from_slice(b": OpenPGP signature not allowed here");
            ctx.error_die(&m);
        }
        // unknown format
        let mut m = b"syntax error in ".to_vec();
        m.extend_from_slice(desc);
        m.extend_from_slice(b" at line ");
        m.extend_from_slice(li.to_string().as_bytes());
        m.extend_from_slice(b": line with unknown format (not field-colon-value)");
        ctx.error_die(&m);
    }

    // return defined($cf) — Some once any field line was seen
    cf
}

// ---------------------------------------------------------------------------
// Dpkg::Vendor — origins files + vendor object dispatch
// ---------------------------------------------------------------------------

const VENDOR_MODULES: [&str; 4] = ["Debian", "Default", "Devuan", "Ubuntu"];

struct VendorDb {
    origins: Vec<u8>,
    info_cache: HashMap<Vec<u8>, Option<ControlFields>>,
}

impl VendorDb {
    fn new() -> Self {
        // $origins = "$Dpkg::CONFDIR/origins"; override only if truthy
        let origins = match env_var(b"DPKG_ORIGINS_DIR") {
            Some(d) if perl_true(Some(&d)) => d,
            _ => b"/etc/dpkg/origins".to_vec(),
        };
        Self {
            origins,
            info_cache: HashMap::new(),
        }
    }

    fn join(&self, name: &[u8]) -> Vec<u8> {
        let mut p = self.origins.clone();
        p.push(b'/');
        p.extend_from_slice(name);
        p
    }

    fn file_exists(&mut self, ctx: &mut Ctx, path: &[u8]) -> bool {
        match std::fs::metadata(Path::new(OsStr::from_bytes(path))) {
            Ok(_) => true,
            Err(e) => {
                ctx.bang = e.raw_os_error().unwrap_or(0);
                false
            }
        }
    }

    /// get_vendor_file($vendor) — full candidate algorithm.
    fn get_vendor_file(&mut self, ctx: &mut Ctx, vendor: &[u8]) -> Option<Vec<u8>> {
        let vendor = if vendor.is_empty() {
            b"default"
        } else {
            vendor
        };
        // $vendor_sep = $vendor =~ s{[^A-Za-z0-9]+}{-}gr
        let vendor_sep = regex_replace_all(vendor, &RE_NONALNUM, b"-");
        let mut names: Vec<Vec<u8>> = vec![
            vendor_sep.to_ascii_lowercase(),
            vendor_sep.clone(),
            ucfirst(&vendor_sep.to_ascii_lowercase()),
            ucfirst(&vendor_sep),
        ];
        // obsolete names
        let mut name_seen: HashSet<Vec<u8>> = names.iter().cloned().collect();
        let mut obsolete_names: Vec<Vec<u8>> = Vec::new();
        let mut obsolete_seen: HashSet<Vec<u8>> = HashSet::new();
        let push_obsolete = |n: Vec<u8>,
                             name_seen: &mut HashSet<Vec<u8>>,
                             obsolete_names: &mut Vec<Vec<u8>>,
                             obsolete_seen: &mut HashSet<Vec<u8>>| {
            if !name_seen.contains(&n) {
                name_seen.insert(n.clone());
                obsolete_names.push(n.clone());
                obsolete_seen.insert(n);
            }
        };
        let lc = vendor.to_ascii_lowercase();
        push_obsolete(
            lc.clone(),
            &mut name_seen,
            &mut obsolete_names,
            &mut obsolete_seen,
        );
        push_obsolete(
            vendor.to_vec(),
            &mut name_seen,
            &mut obsolete_names,
            &mut obsolete_seen,
        );
        push_obsolete(
            ucfirst(&lc),
            &mut name_seen,
            &mut obsolete_names,
            &mut obsolete_seen,
        );
        push_obsolete(
            ucfirst(vendor),
            &mut name_seen,
            &mut obsolete_names,
            &mut obsolete_seen,
        );
        // ($vendor =~ s{\s+}{-}g) ? (4 variants) : ()
        let sp = regex_replace_all(vendor, &RE_SPACE, b"-");
        if sp != vendor {
            let lc2 = sp.to_ascii_lowercase();
            push_obsolete(
                lc2.clone(),
                &mut name_seen,
                &mut obsolete_names,
                &mut obsolete_seen,
            );
            push_obsolete(
                sp.clone(),
                &mut name_seen,
                &mut obsolete_names,
                &mut obsolete_seen,
            );
            push_obsolete(
                ucfirst(&lc2),
                &mut name_seen,
                &mut obsolete_names,
                &mut obsolete_seen,
            );
            push_obsolete(
                ucfirst(&sp),
                &mut name_seen,
                &mut obsolete_names,
                &mut obsolete_seen,
            );
        }
        names.extend(obsolete_names.iter().cloned());
        // uniq @names preserving order
        let mut seen = HashSet::new();
        let mut uniq_names = Vec::new();
        for n in names {
            if seen.insert(n.clone()) {
                uniq_names.push(n);
            }
        }
        for name in uniq_names {
            let path = self.join(&name);
            if !self.file_exists(ctx, &path) {
                continue;
            }
            if obsolete_seen.contains(&name) {
                let mut m = name.clone();
                m.extend_from_slice(b" origin filename is deprecated; it should have only alphanumeric or dash characters");
                ctx.warning(&m);
            }
            return Some(path);
        }
        None
    }

    /// get_vendor_info($vendor) — cached ControlFields.
    fn get_vendor_info(&mut self, ctx: &mut Ctx, vendor: &[u8]) -> Option<ControlFields> {
        let vendor = if vendor.is_empty() {
            b"default"
        } else {
            vendor
        };
        // vendor_key = lc $vendor =~ s{[^A-Za-z0-9]+}{}gr
        let key = vendor
            .to_ascii_lowercase()
            .iter()
            .filter(|c| c.is_ascii_alphanumeric())
            .cloned()
            .collect::<Vec<u8>>();
        if let Some(v) = self.info_cache.get(&key) {
            return v.as_ref().map(|f| f.clone_shallow());
        }
        let file = self.get_vendor_file(ctx, vendor)?;
        // $fields->load($file, compression => 0) or error('%s is empty')
        let fpath = Path::new(OsStr::from_bytes(&file));
        let is_dir = fpath.is_dir();
        // perl open('<') succeeds on a directory; reads then fail EISDIR.
        let data = if is_dir {
            Vec::new()
        } else {
            match std::fs::read(fpath) {
                Ok(d) => d,
                Err(e) => {
                    ctx.set_bang(&e);
                    // open() failed → syserr 'cannot read %s'
                    let mut m = b"cannot read ".to_vec();
                    m.extend_from_slice(&file);
                    ctx.syserr(&m);
                }
            }
        };
        let parsed = control_parse(ctx, &data, &file, is_dir);
        // close($fh) or syserr('cannot close %s') — dir close fails EISDIR
        if is_dir {
            ctx.bang = 21; // EISDIR
            let mut m = b"cannot close ".to_vec();
            m.extend_from_slice(&file);
            m.extend_from_slice(b": Is a directory");
            ctx.error_die(&m);
        }
        let fields = match parsed {
            Some(f) => f,
            None => {
                let mut m = file.clone();
                m.extend_from_slice(b" is empty");
                ctx.error_die(&m);
            }
        };
        self.info_cache.insert(key, Some(fields.clone_shallow()));
        Some(fields)
    }

    /// get_current_vendor → Vendor field or None.
    fn get_current_vendor(&mut self, ctx: &mut Ctx, env: &mut BuildEnv) -> Option<Vec<u8>> {
        if env.has(b"DEB_VENDOR") {
            if let Some(v) = env.get(b"DEB_VENDOR") {
                if let Some(f) = self.get_vendor_info(ctx, &v) {
                    if let Some(vendor) = f.get("vendor") {
                        return Some(vendor.to_vec());
                    }
                    return None; // $f defined → return $f->{'Vendor'} (undef)
                }
            }
        }
        if let Some(f) = self.get_vendor_info(ctx, b"default") {
            return f.get("vendor").map(|v| v.to_vec());
        }
        None
    }
}

impl ControlFields {
    fn clone_shallow(&self) -> ControlFields {
        ControlFields {
            fields: self.fields.clone(),
            order: self.order.clone(),
        }
    }
}

fn ucfirst(b: &[u8]) -> Vec<u8> {
    let mut v = b.to_vec();
    if let Some(c) = v.first_mut() {
        if c.is_ascii_lowercase() {
            *c -= 32;
        }
    }
    v
}

static RE_NONALNUM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?-u)[^A-Za-z0-9]+").unwrap());
static RE_SPACE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?-u)\s+").unwrap());

fn regex_replace_all(hay: &[u8], re: &Regex, rep: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut last = 0usize;
    for m in re.find_iter(hay) {
        out.extend_from_slice(&hay[last..m.start()]);
        out.extend_from_slice(rep);
        last = m.end();
    }
    out.extend_from_slice(&hay[last..]);
    out
}

// ---------------------------------------------------------------------------
// Vendor kind dispatch for update-buildflags
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum VendorKind {
    Default,
    Debian,
    Devuan,
    Ubuntu,
}

/// get_vendor_object — resolve module name chain.
fn vendor_kind(
    ctx: &mut Ctx,
    db: &mut VendorDb,
    env: &mut BuildEnv,
    vendor_arg: Option<&[u8]>,
) -> VendorKind {
    let vendor: Vec<u8> = match vendor_arg {
        Some(v) if !v.is_empty() && perl_true(Some(v)) => v.to_vec(),
        _ => match db.get_current_vendor(ctx, env) {
            Some(v) if perl_true(Some(&v)) => v,
            _ => b"Default".to_vec(),
        },
    };
    resolve_kind(ctx, db, env, &vendor, 0)
}

fn resolve_kind(
    ctx: &mut Ctx,
    db: &mut VendorDb,
    _env: &mut BuildEnv,
    vendor: &[u8],
    depth: u32,
) -> VendorKind {
    if depth > 16 {
        return VendorKind::Default;
    }
    // module name candidates
    let parts: Vec<Vec<u8>> = vendor
        .split(|&c| !c.is_ascii_alphanumeric())
        .filter(|p| !p.is_empty())
        .map(|p| p.to_vec())
        .collect();
    let mut names: Vec<Vec<u8>> = Vec::new();
    // join(q{}, map { ucfirst } @parts) and ucfirst lc
    let join_ucfirst: Vec<u8> = parts.iter().flat_map(|p| ucfirst(p)).collect();
    names.push(join_ucfirst);
    let join_ucfirst_lc: Vec<u8> = parts
        .iter()
        .flat_map(|p| ucfirst(&p.to_ascii_lowercase()))
        .collect();
    names.push(join_ucfirst_lc);
    // obsolete: ucfirst $vendor, ucfirst lc, $vendor, lc
    let mut name_seen: HashSet<Vec<u8>> = names.iter().cloned().collect();
    let mut obsolete_names = Vec::new();
    let mut obsolete_seen = HashSet::new();
    let lc = vendor.to_ascii_lowercase();
    for n in [ucfirst(vendor), ucfirst(&lc), vendor.to_vec(), lc.clone()] {
        if !name_seen.contains(&n) {
            name_seen.insert(n.clone());
            obsolete_names.push(n.clone());
            obsolete_seen.insert(n);
        }
    }
    names.extend(obsolete_names.iter().cloned());
    let mut seen = HashSet::new();
    for name in names {
        if !seen.insert(name.clone()) {
            continue;
        }
        let name_s = String::from_utf8_lossy(&name).into_owned();
        if VENDOR_MODULES.contains(&name_s.as_str()) {
            if obsolete_seen.contains(&name) {
                let mut m = b"Dpkg::Vendor::".to_vec();
                m.extend_from_slice(&name);
                m.extend_from_slice(b" module name is deprecated; it should be capitalized with only alphanumeric characters");
                ctx.warning(&m);
            }
            return match name_s.as_str() {
                "Debian" => VendorKind::Debian,
                "Devuan" => VendorKind::Devuan,
                "Ubuntu" => VendorKind::Ubuntu,
                _ => VendorKind::Default,
            };
        }
        // eval require fails silently for non-module names
        let _ = name_s;
    }
    // Parent chain
    if let Some(info) = db.get_vendor_info(ctx, vendor) {
        if let Some(parent) = info.get("parent") {
            let parent = parent.to_vec();
            return resolve_kind(ctx, db, _env, &parent, depth + 1);
        }
    }
    resolve_kind(ctx, db, _env, b"Default", depth + 1)
}

// ---------------------------------------------------------------------------
// Dpkg::BuildOptions
// ---------------------------------------------------------------------------

static RE_OPT_FLAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?-u)^([a-z][a-z0-9_-]*)(?:=(\S*))?$").unwrap());

#[derive(Default)]
struct BuildOptions {
    options: HashMap<Vec<u8>, Option<Vec<u8>>>,
    envvar: Vec<u8>,
}

impl BuildOptions {
    fn new(ctx: &mut Ctx, env: &mut BuildEnv, envvar: &[u8]) -> Self {
        let mut o = Self {
            options: HashMap::new(),
            envvar: envvar.to_vec(),
        };
        let content = env.get(envvar);
        o.merge(ctx, content.as_deref(), envvar);
        o
    }

    fn merge(&mut self, ctx: &mut Ctx, content: Option<&[u8]>, source: &[u8]) {
        let content = match content {
            Some(c) => c,
            None => return,
        };
        for tok in perl_split_ws(content) {
            let caps = match RE_OPT_FLAG.captures(&tok) {
                Some(c) => c,
                None => {
                    let mut m = b"invalid flag in ".to_vec();
                    m.extend_from_slice(source);
                    m.extend_from_slice(b": ");
                    m.extend_from_slice(&tok);
                    ctx.warning(&m);
                    continue;
                }
            };
            let key = caps[1].to_vec();
            let value = caps.get(2).map(|m| m.as_bytes().to_vec());
            self.set(ctx, key, value, Some(source));
        }
    }

    fn set(
        &mut self,
        _ctx: &mut Ctx,
        key: Vec<u8>,
        value: Option<Vec<u8>>,
        _source: Option<&[u8]>,
    ) -> bool {
        // sanity checks
        let key_s = String::from_utf8_lossy(&key).into_owned();
        let mut value = value;
        if matches!(key_s.as_str(), "terse" | "noopt" | "nostrip" | "nocheck") && value.is_some() {
            value = None;
        } else if key_s == "parallel" {
            if value.is_none() {
                value = Some(Vec::new());
            }
            let v = value.clone().unwrap();
            if !v.iter().all(|c| c.is_ascii_digit()) {
                return false;
            }
        }
        self.options.insert(key, value);
        true
    }

    fn get(&self, key: &[u8]) -> Option<&[u8]> {
        self.options.get(key).and_then(|v| v.as_deref())
    }
    fn has(&self, key: &[u8]) -> bool {
        self.options.contains_key(key)
    }

    /// parse_features($option, $use_feature)
    fn parse_features(
        &self,
        ctx: &mut Ctx,
        option: &[u8],
        use_feature: &mut HashMap<Vec<u8>, Option<bool>>,
    ) {
        let val = self.get(option).unwrap_or(b"");
        for mut feature in perl_split_comma(val) {
            feature.make_ascii_lowercase();
            // s/^([+-])//
            let sign = if feature.first() == Some(&b'+') || feature.first() == Some(&b'-') {
                let s = feature.remove(0);
                Some(s)
            } else {
                None
            };
            match sign {
                Some(s) => {
                    let value = s == b'+';
                    if feature == b"all" {
                        for v in use_feature.values_mut() {
                            *v = Some(value);
                        }
                    } else if let Some(slot) = use_feature.get_mut(&feature) {
                        *slot = Some(value);
                    } else {
                        let mut m = b"unknown ".to_vec();
                        m.extend_from_slice(option);
                        m.extend_from_slice(b" feature in ");
                        m.extend_from_slice(&self.envvar);
                        m.extend_from_slice(b" variable: ");
                        m.extend_from_slice(&feature);
                        ctx.warning(&m);
                    }
                }
                None => {
                    let mut m = b"incorrect value in ".to_vec();
                    m.extend_from_slice(option);
                    m.extend_from_slice(b" option of ");
                    m.extend_from_slice(&self.envvar);
                    m.extend_from_slice(b" variable: ");
                    m.extend_from_slice(&feature);
                    ctx.warning(&m);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Dpkg::BuildFlags
// ---------------------------------------------------------------------------

const FLAGS: [&str; 22] = [
    "ASFLAGS",
    "ASFLAGS_FOR_BUILD",
    "CPPFLAGS",
    "CPPFLAGS_FOR_BUILD",
    "CFLAGS",
    "CFLAGS_FOR_BUILD",
    "CXXFLAGS",
    "CXXFLAGS_FOR_BUILD",
    "OBJCFLAGS",
    "OBJCFLAGS_FOR_BUILD",
    "OBJCXXFLAGS",
    "OBJCXXFLAGS_FOR_BUILD",
    "DFLAGS",
    "DFLAGS_FOR_BUILD",
    "FFLAGS",
    "FFLAGS_FOR_BUILD",
    "FCFLAGS",
    "FCFLAGS_FOR_BUILD",
    "LDFLAGS",
    "LDFLAGS_FOR_BUILD",
    "RUSTFLAGS",
    "RUSTFLAGS_FOR_BUILD",
];

#[derive(Default)]
pub struct BuildFlags {
    features: HashMap<Vec<u8>, HashMap<Vec<u8>, Option<bool>>>,
    builtins: HashMap<Vec<u8>, HashMap<Vec<u8>, Option<bool>>>,
    optvals: HashMap<Vec<u8>, Vec<u8>>,
    flags: HashMap<Vec<u8>, Vec<u8>>,
    origin: HashMap<Vec<u8>, Vec<u8>>,
    maintainer: HashSet<Vec<u8>>,
}

impl BuildFlags {
    fn init_vendor_defaults(&mut self) {
        self.features = HashMap::new();
        self.builtins = HashMap::new();
        self.optvals = HashMap::new();
        self.flags = FLAGS
            .iter()
            .map(|f| (f.as_bytes().to_vec(), Vec::new()))
            .collect();
        self.origin = FLAGS
            .iter()
            .map(|f| (f.as_bytes().to_vec(), b"vendor".to_vec()))
            .collect();
        self.maintainer = HashSet::new();
    }

    fn new(ctx: &mut Ctx, env: &mut BuildEnv, arch: &mut Arch, db: &mut VendorDb) -> Self {
        let mut bf = Self::default();
        bf.init_vendor_defaults();
        // run_vendor_hook('update-buildflags', $bf)
        let kind = vendor_kind(ctx, db, env, None);
        match kind {
            VendorKind::Debian | VendorKind::Devuan => {
                bf.set_build_features_debian(ctx, env, arch);
                bf.add_build_flags_debian(ctx, env, arch, db);
            }
            VendorKind::Ubuntu => {
                bf.set_build_features_ubuntu(ctx, env, arch);
                bf.add_build_flags_ubuntu(ctx, env, arch, db);
            }
            VendorKind::Default => {}
        }
        bf
    }

    // -- flag ops ---------------------------------------------------------

    fn set(&mut self, flag: &[u8], value: &[u8], src: Option<&[u8]>, maint: bool) {
        self.flags.insert(flag.to_vec(), value.to_vec());
        if let Some(s) = src {
            self.origin.insert(flag.to_vec(), s.to_vec());
        }
        if maint {
            self.maintainer.insert(flag.to_vec());
        }
    }

    fn strip(&mut self, flag: &[u8], value: &[u8], src: Option<&[u8]>, maint: bool) {
        let strip_set: HashSet<Vec<u8>> = perl_split_ws(value).into_iter().collect();
        let cur = self.flags.get(flag).cloned().unwrap_or_default();
        let kept: Vec<Vec<u8>> = perl_split_space(&cur)
            .into_iter()
            .filter(|t| !strip_set.contains(t))
            .collect();
        let mut nv = Vec::new();
        for (i, t) in kept.iter().enumerate() {
            if i > 0 {
                nv.push(b' ');
            }
            nv.extend_from_slice(t);
        }
        self.flags.insert(flag.to_vec(), nv);
        if let Some(s) = src {
            self.origin.insert(flag.to_vec(), s.to_vec());
        }
        if maint {
            self.maintainer.insert(flag.to_vec());
        }
    }

    fn append(&mut self, flag: &[u8], value: &[u8], src: Option<&[u8]>, maint: bool) {
        let cur = self.flags.get(flag).cloned().unwrap_or_default();
        let mut nv = cur.clone();
        if !cur.is_empty() {
            nv.push(b' ');
        }
        nv.extend_from_slice(value);
        self.flags.insert(flag.to_vec(), nv);
        if let Some(s) = src {
            self.origin.insert(flag.to_vec(), s.to_vec());
        }
        if maint {
            self.maintainer.insert(flag.to_vec());
        }
    }

    fn prepend(&mut self, flag: &[u8], value: &[u8], src: Option<&[u8]>, maint: bool) {
        let cur = self.flags.get(flag).cloned().unwrap_or_default();
        let mut nv = Vec::new();
        if !cur.is_empty() {
            nv.extend_from_slice(value);
            nv.push(b' ');
            nv.extend_from_slice(&cur);
        } else {
            nv.extend_from_slice(value);
        }
        self.flags.insert(flag.to_vec(), nv);
        if let Some(s) = src {
            self.origin.insert(flag.to_vec(), s.to_vec());
        }
        if maint {
            self.maintainer.insert(flag.to_vec());
        }
    }

    // -- feature accessors -------------------------------------------------

    fn set_feature(&mut self, area: &[u8], feature: &[u8], enabled: Option<bool>) {
        self.features
            .entry(area.to_vec())
            .or_default()
            .insert(feature.to_vec(), enabled);
    }
    fn set_builtin(&mut self, area: &[u8], feature: &[u8], enabled: Option<bool>) {
        self.builtins
            .entry(area.to_vec())
            .or_default()
            .insert(feature.to_vec(), enabled);
    }
    fn has_features(&self, area: &[u8]) -> bool {
        self.features.contains_key(area)
    }
    fn get_features(&self, area: &[u8]) -> Option<&HashMap<Vec<u8>, Option<bool>>> {
        self.features.get(area)
    }
    fn get_builtins(&self, area: &[u8]) -> Option<&HashMap<Vec<u8>, Option<bool>>> {
        self.builtins.get(area)
    }
    fn get_feature_areas(&self) -> Vec<Vec<u8>> {
        self.features.keys().cloned().collect()
    }
    /// use_feature — true only if value is Some(true)... perl: any truthy.
    /// Stored values are only 0/1/undef → Some(true)→1 else 0.
    fn use_feature(&self, area: &[u8], feature: &[u8]) -> bool {
        if !self.has_features(area) {
            return false;
        }
        matches!(
            self.features.get(area).and_then(|a| a.get(feature)),
            Some(Some(true))
        )
    }
    /// get_feature — tri-state.
    fn get_feature(&self, area: &[u8], feature: &[u8]) -> Option<bool> {
        if !self.has_features(area) {
            return None;
        }
        self.features
            .get(area)
            .and_then(|a| a.get(feature))
            .copied()
            .flatten()
    }

    fn set_option_value(&mut self, option: &[u8], value: &[u8]) {
        self.optvals.insert(option.to_vec(), value.to_vec());
    }
    fn get_option_value(&self, option: &[u8]) -> Option<&[u8]> {
        self.optvals.get(option).map(|v| v.as_slice())
    }

    // -- queries ------------------------------------------------------------

    fn get(&self, flag: &[u8]) -> Option<&[u8]> {
        self.flags.get(flag).map(|v| v.as_slice())
    }
    fn has(&self, flag: &[u8]) -> bool {
        self.flags.contains_key(flag)
    }
    fn get_origin(&self, flag: &[u8]) -> Option<&[u8]> {
        self.origin.get(flag).map(|v| v.as_slice())
    }
    fn is_maintainer_modified(&self, flag: &[u8]) -> bool {
        self.maintainer.contains(flag)
    }
    fn list(&self) -> Vec<Vec<u8>> {
        let mut v: Vec<Vec<u8>> = self.flags.keys().cloned().collect();
        v.sort();
        v
    }

    // -- config loading -----------------------------------------------------

    fn load_config(&mut self, ctx: &mut Ctx, env: &mut BuildEnv, confdir: &[u8]) {
        // system
        let mut p = confdir.to_vec();
        p.extend_from_slice(b"/buildflags.conf");
        self.update_from_conffile(ctx, &p, b"system");
        // user
        let xdg = env_var(b"XDG_CONFIG_HOME").unwrap_or_default();
        let confdir_user = if !xdg.is_empty() {
            xdg
        } else {
            match env_var(b"HOME") {
                Some(h) if !h.is_empty() => {
                    let mut p = h;
                    p.extend_from_slice(b"/.config");
                    p
                }
                _ => Vec::new(),
            }
        };
        if !confdir_user.is_empty() {
            let mut p = confdir_user;
            p.extend_from_slice(b"/dpkg/buildflags.conf");
            self.update_from_conffile(ctx, &p, b"user");
        }
        self.load_environment_config(ctx, env);
        self.load_maintainer_config(ctx, env);
    }

    fn update_from_conffile(&mut self, ctx: &mut Ctx, file: &[u8], src: &[u8]) {
        // return unless -e $file
        if !Path::new(OsStr::from_bytes(file)).exists() {
            return;
        }
        let data = match std::fs::read(Path::new(OsStr::from_bytes(file))) {
            Ok(d) => d,
            Err(e) => {
                ctx.set_bang(&e);
                let mut m = b"cannot read ".to_vec();
                m.extend_from_slice(file);
                ctx.syserr(&m);
            }
        };
        static RE_CONF: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?i-u)^(append|prepend|set|strip)\s+(\S+)\s+(\S.*\S)\s*$").unwrap()
        });
        let mut lineno = 0usize;
        for raw in data.split(|&c| c == b'\n') {
            lineno += 1;
            let mut line = raw.to_vec();
            chomp_one(&mut line);
            // next if /^\s*#/ or /^\s*$/
            let trimmed_start = line
                .iter()
                .position(|c| !matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r'));
            if let Some(i) = trimmed_start {
                if line[i] == b'#' {
                    continue;
                }
            } else {
                continue;
            }
            if let Some(caps) = RE_CONF.captures(&line) {
                let op = caps[1].to_ascii_lowercase();
                let flag = caps[2].to_vec();
                let value = caps[3].to_vec();
                if !self.flags.contains_key(&flag) {
                    let mut m = b"line ".to_vec();
                    m.extend_from_slice(lineno.to_string().as_bytes());
                    m.extend_from_slice(b" of ");
                    m.extend_from_slice(file);
                    m.extend_from_slice(b" mentions unknown flag ");
                    m.extend_from_slice(&flag);
                    ctx.warning(&m);
                    self.flags.insert(flag.clone(), Vec::new());
                }
                match op.as_slice() {
                    b"set" => self.set(&flag, &value, Some(src), false),
                    b"strip" => self.strip(&flag, &value, Some(src), false),
                    b"append" => self.append(&flag, &value, Some(src), false),
                    b"prepend" => self.prepend(&flag, &value, Some(src), false),
                    _ => {}
                }
            } else {
                let mut m = b"line ".to_vec();
                m.extend_from_slice(lineno.to_string().as_bytes());
                m.extend_from_slice(b" of ");
                m.extend_from_slice(file);
                m.extend_from_slice(b" is invalid, it has been ignored");
                ctx.warning(&m);
            }
        }
    }

    fn load_environment_config(&mut self, _ctx: &mut Ctx, env: &mut BuildEnv) {
        let flags: Vec<Vec<u8>> = self.flags.keys().cloned().collect();
        for flag in flags {
            for (suffix, is_set) in [
                ("_SET", 0u8),
                ("_STRIP", 1),
                ("_APPEND", 2),
                ("_PREPEND", 3),
            ] {
                let mut name = b"DEB_".to_vec();
                name.extend_from_slice(&flag);
                name.extend_from_slice(suffix.as_bytes());
                if env.has(&name) {
                    if let Some(v) = env.get(&name) {
                        match is_set {
                            0 => self.set(&flag, &v, Some(b"env"), false),
                            1 => self.strip(&flag, &v, Some(b"env"), false),
                            2 => self.append(&flag, &v, Some(b"env"), false),
                            _ => self.prepend(&flag, &v, Some(b"env"), false),
                        }
                    }
                }
            }
        }
    }

    fn load_maintainer_config(&mut self, _ctx: &mut Ctx, env: &mut BuildEnv) {
        let flags: Vec<Vec<u8>> = self.flags.keys().cloned().collect();
        for flag in flags {
            for (suffix, is_set) in [
                ("_MAINT_SET", 0u8),
                ("_MAINT_STRIP", 1),
                ("_MAINT_APPEND", 2),
                ("_MAINT_PREPEND", 3),
            ] {
                let mut name = b"DEB_".to_vec();
                name.extend_from_slice(&flag);
                name.extend_from_slice(suffix.as_bytes());
                if env.has(&name) {
                    if let Some(v) = env.get(&name) {
                        match is_set {
                            0 => self.set(&flag, &v, None, true),
                            1 => self.strip(&flag, &v, None, true),
                            2 => self.append(&flag, &v, None, true),
                            _ => self.prepend(&flag, &v, None, true),
                        }
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Vendor feature/flag logic — Debian base + Ubuntu overrides
// ---------------------------------------------------------------------------

const COMPILE_FLAGS: [&str; 6] = [
    "CFLAGS",
    "CXXFLAGS",
    "OBJCFLAGS",
    "OBJCXXFLAGS",
    "FFLAGS",
    "FCFLAGS",
];

fn fkey(s: &str) -> Vec<u8> {
    s.as_bytes().to_vec()
}

fn builtin_pie_arch(arch: &[u8]) -> bool {
    const LIST: [&str; 29] = [
        "amd64",
        "arm64",
        "armel",
        "armhf",
        "hurd-amd64",
        "hurd-i386",
        "i386",
        "kfreebsd-amd64",
        "kfreebsd-i386",
        "loong64",
        "mips",
        "mips64",
        "mips64el",
        "mips64r6",
        "mips64r6el",
        "mipsel",
        "mipsn32",
        "mipsn32el",
        "mipsn32r6",
        "mipsn32r6el",
        "mipsr6",
        "mipsr6el",
        "powerpc",
        "ppc64",
        "ppc64el",
        "riscv64",
        "s390x",
        "sparc",
        "sparc64",
    ];
    LIST.iter().any(|a| arch == a.as_bytes())
}

fn time32_arch(arch: &[u8]) -> bool {
    const LIST: [&str; 27] = [
        "arm",
        "armeb",
        "armel",
        "armhf",
        "hppa",
        "i386",
        "hurd-i386",
        "kfreebsd-i386",
        "m68k",
        "mips",
        "mipsel",
        "mipsn32",
        "mipsn32el",
        "mipsn32r6",
        "mipsn32r6el",
        "mipsr6",
        "mipsr6el",
        "nios2",
        "powerpc",
        "powerpcel",
        "powerpcspe",
        "s390",
        "sh3",
        "sh3eb",
        "sh4",
        "sh4eb",
        "sparc",
    ];
    LIST.iter().any(|a| arch == a.as_bytes())
}

impl BuildFlags {
    /// Dpkg::Vendor::Debian::set_build_features (with init hook).
    fn set_build_features_debian(&mut self, ctx: &mut Ctx, env: &mut BuildEnv, arch: &mut Arch) {
        // %use_feature defaults
        let mut use_feature: HashMap<Vec<u8>, HashMap<Vec<u8>, Option<bool>>> = HashMap::new();
        let mut builtin_feature: HashMap<Vec<u8>, HashMap<Vec<u8>, Option<bool>>> = HashMap::new();
        let area = |m: &mut HashMap<Vec<u8>, HashMap<Vec<u8>, Option<bool>>>,
                    a: &str,
                    pairs: &[(&str, Option<bool>)]| {
            let mut h = HashMap::new();
            for (k, v) in pairs {
                h.insert(fkey(k), *v);
            }
            m.insert(fkey(a), h);
        };
        area(&mut use_feature, "future", &[("lfs", Some(false))]);
        area(&mut use_feature, "abi", &[("lfs", None), ("time64", None)]);
        area(
            &mut use_feature,
            "qa",
            &[
                ("bug", Some(false)),
                ("bug-implicit-func", None),
                ("canary", Some(false)),
                ("framepointer", Some(false)),
            ],
        );
        area(
            &mut use_feature,
            "reproducible",
            &[
                ("timeless", Some(true)),
                ("fixfilepath", Some(true)),
                ("fixdebugpath", Some(true)),
            ],
        );
        area(&mut use_feature, "optimize", &[("lto", Some(false))]);
        area(
            &mut use_feature,
            "sanitize",
            &[
                ("address", Some(false)),
                ("thread", Some(false)),
                ("leak", Some(false)),
                ("undefined", Some(false)),
            ],
        );
        area(
            &mut use_feature,
            "hardening",
            &[
                ("pie", None),
                ("stackprotector", Some(true)),
                ("stackprotectorstrong", Some(true)),
                ("stackclash", Some(true)),
                ("fortify", Some(true)),
                ("format", Some(true)),
                ("relro", Some(true)),
                ("bindnow", Some(false)),
                ("branch", Some(true)),
            ],
        );
        area(
            &mut builtin_feature,
            "abi",
            &[("lfs", Some(false)), ("time64", Some(false))],
        );
        area(&mut builtin_feature, "hardening", &[("pie", Some(true))]);

        let host_arch = arch.get_host_arch(ctx, env);
        let tuple = arch.tables.debarch_to_debtuple(ctx, &host_arch);
        let (abi_bits, abi_endian) = arch.tables.debarch_to_abiattrs(ctx, &host_arch);
        let abi = tuple[0].clone();
        let libc = tuple[1].clone();
        let os = tuple[2].clone();
        let cpu = tuple[3].clone();
        let _ = abi_endian;

        let all_defined = [&abi, &libc, &os, &cpu].iter().all(|f| f.is_some());
        if !all_defined {
            let mut m = b"unknown host architecture '".to_vec();
            m.extend_from_slice(&host_arch);
            m.push(b'\'');
            ctx.warning(&m);
        }
        let (abi_s, os_s, cpu_s) = if all_defined {
            (
                abi.clone().unwrap_or_default(),
                os.clone().unwrap_or_default(),
                cpu.clone().unwrap_or_default(),
            )
        } else {
            (Vec::new(), Vec::new(), Vec::new())
        };
        // NOTE: libc stays Option (undef) — warnings on eq comparisons.
        let _ = &abi_s;

        let (abi_bits_v, abi_endian_v) = (abi_bits, abi_endian);
        if abi_bits_v.is_none() || abi_endian_v.is_none() {
            let mut m = b"unknown abi attributes for architecture '".to_vec();
            m.extend_from_slice(&host_arch);
            m.push(b'\'');
            ctx.warning(&m);
        }
        let abi_bits_i: i64 = abi_bits_v
            .as_deref()
            .and_then(|b| std::str::from_utf8(b).ok())
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let _ = abi_endian_v;

        if !builtin_pie_arch(&host_arch) {
            builtin_feature
                .get_mut(b"hardening".as_slice())
                .unwrap()
                .insert(fkey("pie"), Some(false));
        }
        if abi_bits_i != 32 {
            builtin_feature
                .get_mut(b"abi".as_slice())
                .unwrap()
                .insert(fkey("lfs"), Some(true));
        }
        // time64 builtin
        // $abi_bits != 32 || $arch !~ time32 || $libc eq 'musl' — short-circuit order.
        let abi_ne32 = abi_bits_i != 32;
        let not_time32 = !time32_arch(&host_arch);
        let mut time64_builtin = abi_ne32 || not_time32;
        if !time64_builtin {
            time64_builtin = match &libc {
                Some(l) => l == b"musl",
                None => {
                    let w = b"Use of uninitialized value $libc in string eq at /usr/share/perl5/Dpkg/Vendor/Debian.pm line 254.".to_vec();
                    ctx.perl_warn(&w);
                    false
                }
            };
        }
        if time64_builtin {
            builtin_feature
                .get_mut(b"abi".as_slice())
                .unwrap()
                .insert(fkey("time64"), Some(true));
        }

        // init_build_features hook — Debian: no-op; Ubuntu handled by caller
        // (Ubuntu::init_build_features is invoked inside SUPER::set_build_features
        // for Ubuntu objects; we emulate by calling it here when needed —
        // handled in set_build_features_ubuntu which duplicates this flow.)

        // BuildOptions
        let opts_build = BuildOptions::new(ctx, env, b"DEB_BUILD_OPTIONS");
        let opts_maint = BuildOptions::new(ctx, env, b"DEB_BUILD_MAINT_OPTIONS");

        let mut areas: Vec<Vec<u8>> = use_feature.keys().cloned().collect();
        areas.sort();
        for a in &areas {
            if let Some(u) = use_feature.get_mut(a) {
                let mut u2 = std::mem::take(u);
                opts_build.parse_features(ctx, a, &mut u2);
                opts_maint.parse_features(ctx, a, &mut u2);
                *u = u2;
            }
        }

        // ## Area: abi
        if host_arch == b"hurd-i386" || host_arch == b"kfreebsd-i386" {
            use_feature
                .get_mut(b"abi".as_slice())
                .unwrap()
                .insert(fkey("time64"), Some(false));
        } else {
            let cur = use_feature
                .get(b"abi".as_slice())
                .unwrap()
                .get(b"time64".as_slice())
                .copied()
                .flatten();
            if cur.is_none() {
                let v = if host_arch == b"i386" {
                    Some(false)
                } else {
                    Some(true)
                };
                use_feature
                    .get_mut(b"abi".as_slice())
                    .unwrap()
                    .insert(fkey("time64"), v);
            }
        }
        let cc_list = [
            "armel", "armhf", "hppa", "m68k", "mips", "mipsel", "powerpc", "sh4",
        ];
        let cc_time64: &[u8] = if cc_list.iter().any(|a| host_arch == a.as_bytes()) {
            b"1"
        } else {
            b"0"
        };
        self.set_option_value(b"cc-abi-time64", cc_time64);

        let time64_on = use_feature
            .get(b"abi".as_slice())
            .and_then(|a| a.get(b"time64".as_slice()))
            .copied()
            .flatten()
            .unwrap_or(false);
        let builtin_time64 = builtin_feature
            .get(b"abi".as_slice())
            .and_then(|a| a.get(b"time64".as_slice()))
            .copied()
            .flatten()
            .unwrap_or(false);
        if time64_on && !builtin_time64 {
            // $libc eq 'gnu' — undef warns at Debian.pm:300
            let is_gnu = match &libc {
                Some(l) => l == b"gnu",
                None => {
                    let w = b"Use of uninitialized value $libc in string eq at /usr/share/perl5/Dpkg/Vendor/Debian.pm line 300.".to_vec();
                    ctx.perl_warn(&w);
                    false
                }
            };
            if is_gnu {
                use_feature
                    .get_mut(b"abi".as_slice())
                    .unwrap()
                    .insert(fkey("lfs"), Some(true));
            }
            use_feature
                .get_mut(b"qa".as_slice())
                .unwrap()
                .insert(fkey("bug-implicit-func"), Some(true));
        }

        // lfs alias
        let lfs_val = use_feature
            .get(b"abi".as_slice())
            .and_then(|a| a.get(b"lfs".as_slice()))
            .copied()
            .flatten();
        let future_lfs = use_feature
            .get(b"future".as_slice())
            .and_then(|a| a.get(b"lfs".as_slice()))
            .copied()
            .flatten();
        let abi_lfs = lfs_val.or(future_lfs);
        use_feature
            .get_mut(b"abi".as_slice())
            .unwrap()
            .insert(fkey("lfs"), abi_lfs);
        use_feature
            .get_mut(b"future".as_slice())
            .unwrap()
            .insert(fkey("lfs"), abi_lfs);

        // qa bug-implicit-func //= bug
        let bif = use_feature
            .get(b"qa".as_slice())
            .and_then(|a| a.get(b"bug-implicit-func".as_slice()))
            .copied()
            .flatten();
        if bif.is_none() {
            let bug = use_feature
                .get(b"qa".as_slice())
                .and_then(|a| a.get(b"bug".as_slice()))
                .copied()
                .flatten();
            use_feature
                .get_mut(b"qa".as_slice())
                .unwrap()
                .insert(fkey("bug-implicit-func"), bug);
        }

        // ## Area: reproducible
        let fixfp = use_feature
            .get(b"reproducible".as_slice())
            .and_then(|a| a.get(b"fixfilepath".as_slice()))
            .copied()
            .flatten()
            .unwrap_or(false);
        let fixdp = use_feature
            .get(b"reproducible".as_slice())
            .and_then(|a| a.get(b"fixdebugpath".as_slice()))
            .copied()
            .flatten()
            .unwrap_or(false);
        if fixfp || fixdp {
            let cwd = std::env::current_dir()
                .map(|p| p.as_os_str().as_bytes().to_vec())
                .unwrap_or_default();
            let build_path = perl_or(env_var(b"DEB_BUILD_PATH").as_deref(), &cwd).to_vec();
            self.set_option_value(b"build-path", &build_path);
            static RE_UNSAFE: LazyLock<Regex> =
                LazyLock::new(|| Regex::new(r"(?-u)[^-+:.0-9a-zA-Z~/_]").unwrap());
            if RE_UNSAFE.is_match(&build_path) {
                use_feature
                    .get_mut(b"reproducible".as_slice())
                    .unwrap()
                    .insert(fkey("fixfilepath"), Some(false));
                use_feature
                    .get_mut(b"reproducible".as_slice())
                    .unwrap()
                    .insert(fkey("fixdebugpath"), Some(false));
            }
        }

        // ## Area: optimize
        let opt_level: &[u8] = if opts_build.has(b"noopt") { b"0" } else { b"2" };
        self.set_option_value(b"optimize-level", opt_level);

        // ## Area: sanitize
        let san = |uf: &HashMap<Vec<u8>, HashMap<Vec<u8>, Option<bool>>>, f: &str| {
            uf.get(b"sanitize".as_slice())
                .and_then(|a| a.get(fkey(f).as_slice()))
                .copied()
                .flatten()
                .unwrap_or(false)
        };
        if san(&use_feature, "address") && san(&use_feature, "thread") {
            use_feature
                .get_mut(b"sanitize".as_slice())
                .unwrap()
                .insert(fkey("thread"), Some(false));
        }
        if san(&use_feature, "address") || san(&use_feature, "thread") {
            use_feature
                .get_mut(b"sanitize".as_slice())
                .unwrap()
                .insert(fkey("leak"), Some(false));
        }

        // ## Area: hardening masks
        let os_is = |v: &[u8]| os_s == v;
        let cpu_is = |v: &[u8]| cpu_s == v;
        if !(os_is(b"linux") || os_is(b"kfreebsd") || os_is(b"hurd"))
            || cpu_is(b"alpha")
            || cpu_is(b"hppa")
            || cpu_is(b"ia64")
        {
            use_feature
                .get_mut(b"hardening".as_slice())
                .unwrap()
                .insert(fkey("pie"), Some(false));
        }
        if cpu_is(b"ia64")
            || cpu_is(b"alpha")
            || cpu_is(b"hppa")
            || cpu_is(b"nios2")
            || host_arch == b"arm"
        {
            use_feature
                .get_mut(b"hardening".as_slice())
                .unwrap()
                .insert(fkey("stackprotector"), Some(false));
        }
        if !(host_arch == b"amd64"
            || host_arch == b"arm64"
            || host_arch == b"armhf"
            || host_arch == b"armel")
        {
            use_feature
                .get_mut(b"hardening".as_slice())
                .unwrap()
                .insert(fkey("stackclash"), Some(false));
        }
        if cpu_is(b"ia64") || cpu_is(b"hppa") {
            use_feature
                .get_mut(b"hardening".as_slice())
                .unwrap()
                .insert(fkey("relro"), Some(false));
        }
        if !(cpu_is(b"amd64") || cpu_is(b"arm64")) {
            use_feature
                .get_mut(b"hardening".as_slice())
                .unwrap()
                .insert(fkey("branch"), Some(false));
        }
        self.set_option_value(b"hardening-branch-cpu", &cpu_s);

        // fortify masked by optimize-level == 0
        let cur_level = self
            .get_option_value(b"optimize-level")
            .unwrap_or(b"")
            .to_vec();
        let level_num: i64 = String::from_utf8_lossy(&cur_level).parse().unwrap_or(0);
        if level_num == 0 {
            use_feature
                .get_mut(b"hardening".as_slice())
                .unwrap()
                .insert(fkey("fortify"), Some(false));
        }
        self.set_option_value(b"fortify-level", b"2");

        // logical interactions (numeric == 0 on possibly-undef → treat None as 0? perl: undef==0 warns+true)
        let hf_get =
            |uf: &HashMap<Vec<u8>, HashMap<Vec<u8>, Option<bool>>>, f: &str| -> Option<bool> {
                uf.get(b"hardening".as_slice())
                    .and_then(|a| a.get(fkey(f).as_slice()))
                    .copied()
                    .flatten()
            };
        if hf_get(&use_feature, "relro") == Some(false) {
            use_feature
                .get_mut(b"hardening".as_slice())
                .unwrap()
                .insert(fkey("bindnow"), Some(false));
        }
        if hf_get(&use_feature, "stackprotector") == Some(false) {
            use_feature
                .get_mut(b"hardening".as_slice())
                .unwrap()
                .insert(fkey("stackprotectorstrong"), Some(false));
        }

        // ## Commit
        let mut bareas: Vec<Vec<u8>> = builtin_feature.keys().cloned().collect();
        bareas.sort();
        for a in bareas {
            if let Some(h) = builtin_feature.get(&a) {
                for (f, v) in h {
                    self.set_builtin(&a, f, *v);
                }
            }
        }
        let mut fareas: Vec<Vec<u8>> = use_feature.keys().cloned().collect();
        fareas.sort();
        for a in fareas {
            if let Some(h) = use_feature.get(&a) {
                for (f, v) in h {
                    self.set_feature(&a, f, *v);
                }
            }
        }
    }

    /// _lto_disabled() — reads /usr/share/lto-disabled-list + debian/control.
    fn ubuntu_lto_disabled(
        &self,
        ctx: &mut Ctx,
        env: &mut BuildEnv,
        arch: &mut Arch,
        host_arch: &[u8],
    ) -> bool {
        let _ = (ctx, env, arch);
        let list_path = b"/usr/share/lto-disabled-list/lto-disabled-list".to_vec();
        let list = match std::fs::read(Path::new(OsStr::from_bytes(&list_path))) {
            Ok(d) => d,
            Err(_) => return false,
        };
        // -r debian/control
        if !Path::new("debian/control").exists() {
            return false;
        }
        // Dpkg::Control::Info->get_source → first stanza's Source field
        let ctrl = match std::fs::read("debian/control") {
            Ok(d) => d,
            Err(_) => return false,
        };
        let src = control_first_source(&ctrl);
        let src = match src {
            Some(s) if !s.is_empty() => s,
            _ => return false,
        };
        // read disabled-list lines; m/^$src\s/ then m/^$src\s.*(any|$arch)\s/
        for line in list.split(|&c| c == b'\n') {
            let mut l = line.to_vec();
            chomp_one(&mut l);
            // perl regex with interpolated $src/$arch — build pattern
            let src_re = String::from_utf8_lossy(&src).into_owned();
            let arch_re = String::from_utf8_lossy(host_arch).into_owned();
            let pat1 = format!("^{}\\s", src_re);
            let pat2 = format!("^{}\\s.*(any|{})\\s", src_re, arch_re);
            let (re1, re2) = match (Regex::new(&pat1), Regex::new(&pat2)) {
                (Ok(a), Ok(b)) => (a, b),
                _ => return false,
            };
            if re1.is_match(&l) {
                return re2.is_match(&l);
            }
        }
        false
    }

    /// Ubuntu::set_build_features = SUPER + extras. We re-run the Debian
    /// flow with the Ubuntu init hook injected. To avoid duplicating the
    /// whole Debian body, set_build_features_debian is parameterized below.
    fn set_build_features_ubuntu(&mut self, ctx: &mut Ctx, env: &mut BuildEnv, arch: &mut Arch) {
        // Debian SUPER with Ubuntu init hook:
        // We achieve this by calling a shared inner routine.
        self.set_build_features_inner(ctx, env, arch, true);
        let host_arch = arch.get_host_arch(ctx, env);
        let cur = self
            .get_option_value(b"optimize-level")
            .unwrap_or(b"")
            .to_vec();
        let level_num: i64 = String::from_utf8_lossy(&cur).parse().unwrap_or(0);
        if host_arch == b"ppc64el" && level_num != 0 {
            self.set_option_value(b"optimize-level", b"3");
        }
        self.set_option_value(b"fortify-level", b"3");
        if host_arch == b"armhf" {
            self.set_feature(b"hardening", b"stackclash", Some(false));
        }
    }

    /// Shared Debian::set_build_features body; `ubuntu_init` injects the
    /// Ubuntu init_build_features hook at the right point.
    fn set_build_features_inner(
        &mut self,
        ctx: &mut Ctx,
        env: &mut BuildEnv,
        arch: &mut Arch,
        ubuntu_init: bool,
    ) {
        if !ubuntu_init {
            self.set_build_features_debian(ctx, env, arch);
            return;
        }
        // For Ubuntu we must interleave: run Debian body but with the init
        // hook applied after builtin mask computation and before
        // BuildOptions parsing. Easiest faithful approach: duplicate the
        // Debian body here with the hook call inserted.
        self.set_build_features_debian_ubuntu(ctx, env, arch);
    }

    fn set_build_features_debian_ubuntu(
        &mut self,
        ctx: &mut Ctx,
        env: &mut BuildEnv,
        arch: &mut Arch,
    ) {
        // Identical to set_build_features_debian except init hook.
        // To keep this manageable we temporarily run the Debian routine
        // with a flag — implemented by refactoring: the Debian routine
        // already calls no hook; we replicate by calling the pieces.
        // Simplest correct approach: run the full Debian routine on a
        // scratch copy is wrong (it commits). Instead we inline a variant.
        self.set_build_features_variant(ctx, env, arch, true);
    }

    /// The real implementation with hook injection point.
    fn set_build_features_variant(
        &mut self,
        ctx: &mut Ctx,
        env: &mut BuildEnv,
        arch: &mut Arch,
        ubuntu: bool,
    ) {
        // This is a full copy of set_build_features_debian with the
        // init_build_features hook inserted before BuildOptions parsing.
        // (Kept as a variant to preserve exact ordering.)
        let mut use_feature: HashMap<Vec<u8>, HashMap<Vec<u8>, Option<bool>>> = HashMap::new();
        let mut builtin_feature: HashMap<Vec<u8>, HashMap<Vec<u8>, Option<bool>>> = HashMap::new();
        macro_rules! area {
            ($m:expr, $a:expr, $($k:expr => $v:expr),* $(,)?) => {{
                let mut h = HashMap::new();
                $( h.insert(fkey($k), $v); )*
                $m.insert(fkey($a), h);
            }};
        }
        area!(use_feature, "future", "lfs" => Some(false));
        area!(use_feature, "abi", "lfs" => None, "time64" => None);
        area!(use_feature, "qa", "bug" => Some(false), "bug-implicit-func" => None, "canary" => Some(false), "framepointer" => Some(false));
        area!(use_feature, "reproducible", "timeless" => Some(true), "fixfilepath" => Some(true), "fixdebugpath" => Some(true));
        area!(use_feature, "optimize", "lto" => Some(false));
        area!(use_feature, "sanitize", "address" => Some(false), "thread" => Some(false), "leak" => Some(false), "undefined" => Some(false));
        area!(use_feature, "hardening", "pie" => None, "stackprotector" => Some(true), "stackprotectorstrong" => Some(true), "stackclash" => Some(true), "fortify" => Some(true), "format" => Some(true), "relro" => Some(true), "bindnow" => Some(false), "branch" => Some(true));
        area!(builtin_feature, "abi", "lfs" => Some(false), "time64" => Some(false));
        area!(builtin_feature, "hardening", "pie" => Some(true));

        let host_arch = arch.get_host_arch(ctx, env);
        let tuple = arch.tables.debarch_to_debtuple(ctx, &host_arch);
        let (abi_bits, abi_endian) = arch.tables.debarch_to_abiattrs(ctx, &host_arch);
        let abi = tuple[0].clone();
        let libc = tuple[1].clone();
        let os = tuple[2].clone();
        let cpu = tuple[3].clone();
        let _ = abi_endian;

        let all_defined = [&abi, &libc, &os, &cpu].iter().all(|f| f.is_some());
        if !all_defined {
            let mut m = b"unknown host architecture '".to_vec();
            m.extend_from_slice(&host_arch);
            m.push(b'\'');
            ctx.warning(&m);
        }
        let (os_s, cpu_s) = if all_defined {
            (
                os.clone().unwrap_or_default(),
                cpu.clone().unwrap_or_default(),
            )
        } else {
            (Vec::new(), Vec::new())
        };
        let _ = &os_s;

        if abi_bits.is_none() || abi_endian.is_none() {
            let mut m = b"unknown abi attributes for architecture '".to_vec();
            m.extend_from_slice(&host_arch);
            m.push(b'\'');
            ctx.warning(&m);
        }
        let abi_bits_i: i64 = abi_bits
            .as_deref()
            .and_then(|b| std::str::from_utf8(b).ok())
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);

        if !builtin_pie_arch(&host_arch) {
            builtin_feature
                .get_mut(b"hardening".as_slice())
                .unwrap()
                .insert(fkey("pie"), Some(false));
        }
        if abi_bits_i != 32 {
            builtin_feature
                .get_mut(b"abi".as_slice())
                .unwrap()
                .insert(fkey("lfs"), Some(true));
        }
        // $abi_bits != 32 || $arch !~ time32 || $libc eq 'musl' — short-circuit order.
        let abi_ne32 = abi_bits_i != 32;
        let not_time32 = !time32_arch(&host_arch);
        let mut time64_builtin = abi_ne32 || not_time32;
        if !time64_builtin {
            time64_builtin = match &libc {
                Some(l) => l == b"musl",
                None => {
                    let w = b"Use of uninitialized value $libc in string eq at /usr/share/perl5/Dpkg/Vendor/Debian.pm line 254.".to_vec();
                    ctx.perl_warn(&w);
                    false
                }
            };
        }
        if time64_builtin {
            builtin_feature
                .get_mut(b"abi".as_slice())
                .unwrap()
                .insert(fkey("time64"), Some(true));
        }

        // init_build_features hook
        if ubuntu {
            // Ubuntu::init_build_features — but it needs &self for lto_disabled;
            // call the pieces directly (they don't use self except _lto_disabled
            // which uses no self state).
            if [b"amd64".as_slice(), b"arm64", b"ppc64el", b"s390x"].contains(&host_arch.as_slice())
            {
                use_feature
                    .get_mut(b"optimize".as_slice())
                    .unwrap()
                    .insert(fkey("lto"), Some(true));
                if self.ubuntu_lto_disabled(ctx, env, arch, &host_arch) {
                    use_feature
                        .get_mut(b"optimize".as_slice())
                        .unwrap()
                        .insert(fkey("lto"), Some(false));
                }
            }
            if [b"amd64".as_slice(), b"arm64", b"riscv64", b"s390x"].contains(&host_arch.as_slice())
            {
                use_feature
                    .get_mut(b"qa".as_slice())
                    .unwrap()
                    .insert(fkey("framepointer"), Some(true));
            }
        }
        // Debian init_build_features is a no-op.

        let opts_build = BuildOptions::new(ctx, env, b"DEB_BUILD_OPTIONS");
        let opts_maint = BuildOptions::new(ctx, env, b"DEB_BUILD_MAINT_OPTIONS");

        let mut areas: Vec<Vec<u8>> = use_feature.keys().cloned().collect();
        areas.sort();
        for a in &areas {
            if let Some(u) = use_feature.get_mut(a) {
                let mut u2 = std::mem::take(u);
                opts_build.parse_features(ctx, a, &mut u2);
                opts_maint.parse_features(ctx, a, &mut u2);
                *u = u2;
            }
        }

        // abi area
        if host_arch == b"hurd-i386" || host_arch == b"kfreebsd-i386" {
            use_feature
                .get_mut(b"abi".as_slice())
                .unwrap()
                .insert(fkey("time64"), Some(false));
        } else {
            let cur = use_feature
                .get(b"abi".as_slice())
                .unwrap()
                .get(b"time64".as_slice())
                .copied()
                .flatten();
            if cur.is_none() {
                let v = if host_arch == b"i386" {
                    Some(false)
                } else {
                    Some(true)
                };
                use_feature
                    .get_mut(b"abi".as_slice())
                    .unwrap()
                    .insert(fkey("time64"), v);
            }
        }
        let cc_list = [
            "armel", "armhf", "hppa", "m68k", "mips", "mipsel", "powerpc", "sh4",
        ];
        let cc_time64: &[u8] = if cc_list.iter().any(|a| host_arch == a.as_bytes()) {
            b"1"
        } else {
            b"0"
        };
        self.set_option_value(b"cc-abi-time64", cc_time64);

        let time64_on = use_feature
            .get(b"abi".as_slice())
            .and_then(|a| a.get(b"time64".as_slice()))
            .copied()
            .flatten()
            .unwrap_or(false);
        let builtin_time64 = builtin_feature
            .get(b"abi".as_slice())
            .and_then(|a| a.get(b"time64".as_slice()))
            .copied()
            .flatten()
            .unwrap_or(false);
        if time64_on && !builtin_time64 {
            let is_gnu = match &libc {
                Some(l) => l == b"gnu",
                None => {
                    let w = b"Use of uninitialized value $libc in string eq at /usr/share/perl5/Dpkg/Vendor/Debian.pm line 300.".to_vec();
                    ctx.perl_warn(&w);
                    false
                }
            };
            if is_gnu {
                use_feature
                    .get_mut(b"abi".as_slice())
                    .unwrap()
                    .insert(fkey("lfs"), Some(true));
            }
            use_feature
                .get_mut(b"qa".as_slice())
                .unwrap()
                .insert(fkey("bug-implicit-func"), Some(true));
        }

        let lfs_val = use_feature
            .get(b"abi".as_slice())
            .and_then(|a| a.get(b"lfs".as_slice()))
            .copied()
            .flatten();
        let future_lfs = use_feature
            .get(b"future".as_slice())
            .and_then(|a| a.get(b"lfs".as_slice()))
            .copied()
            .flatten();
        let abi_lfs = lfs_val.or(future_lfs);
        use_feature
            .get_mut(b"abi".as_slice())
            .unwrap()
            .insert(fkey("lfs"), abi_lfs);
        use_feature
            .get_mut(b"future".as_slice())
            .unwrap()
            .insert(fkey("lfs"), abi_lfs);

        let bif = use_feature
            .get(b"qa".as_slice())
            .and_then(|a| a.get(b"bug-implicit-func".as_slice()))
            .copied()
            .flatten();
        if bif.is_none() {
            let bug = use_feature
                .get(b"qa".as_slice())
                .and_then(|a| a.get(b"bug".as_slice()))
                .copied()
                .flatten();
            use_feature
                .get_mut(b"qa".as_slice())
                .unwrap()
                .insert(fkey("bug-implicit-func"), bug);
        }

        let fixfp = use_feature
            .get(b"reproducible".as_slice())
            .and_then(|a| a.get(b"fixfilepath".as_slice()))
            .copied()
            .flatten()
            .unwrap_or(false);
        let fixdp = use_feature
            .get(b"reproducible".as_slice())
            .and_then(|a| a.get(b"fixdebugpath".as_slice()))
            .copied()
            .flatten()
            .unwrap_or(false);
        if fixfp || fixdp {
            let cwd = std::env::current_dir()
                .map(|p| p.as_os_str().as_bytes().to_vec())
                .unwrap_or_default();
            let build_path = perl_or(env_var(b"DEB_BUILD_PATH").as_deref(), &cwd).to_vec();
            self.set_option_value(b"build-path", &build_path);
            static RE_UNSAFE: LazyLock<Regex> =
                LazyLock::new(|| Regex::new(r"(?-u)[^-+:.0-9a-zA-Z~/_]").unwrap());
            if RE_UNSAFE.is_match(&build_path) {
                use_feature
                    .get_mut(b"reproducible".as_slice())
                    .unwrap()
                    .insert(fkey("fixfilepath"), Some(false));
                use_feature
                    .get_mut(b"reproducible".as_slice())
                    .unwrap()
                    .insert(fkey("fixdebugpath"), Some(false));
            }
        }

        let opt_level: &[u8] = if opts_build.has(b"noopt") { b"0" } else { b"2" };
        self.set_option_value(b"optimize-level", opt_level);

        let san = |uf: &HashMap<Vec<u8>, HashMap<Vec<u8>, Option<bool>>>, f: &str| {
            uf.get(b"sanitize".as_slice())
                .and_then(|a| a.get(fkey(f).as_slice()))
                .copied()
                .flatten()
                .unwrap_or(false)
        };
        if san(&use_feature, "address") && san(&use_feature, "thread") {
            use_feature
                .get_mut(b"sanitize".as_slice())
                .unwrap()
                .insert(fkey("thread"), Some(false));
        }
        if san(&use_feature, "address") || san(&use_feature, "thread") {
            use_feature
                .get_mut(b"sanitize".as_slice())
                .unwrap()
                .insert(fkey("leak"), Some(false));
        }

        let os_is = |v: &[u8]| os_s == v;
        let cpu_is = |v: &[u8]| cpu_s == v;
        if !(os_is(b"linux") || os_is(b"kfreebsd") || os_is(b"hurd"))
            || cpu_is(b"alpha")
            || cpu_is(b"hppa")
            || cpu_is(b"ia64")
        {
            use_feature
                .get_mut(b"hardening".as_slice())
                .unwrap()
                .insert(fkey("pie"), Some(false));
        }
        if cpu_is(b"ia64")
            || cpu_is(b"alpha")
            || cpu_is(b"hppa")
            || cpu_is(b"nios2")
            || host_arch == b"arm"
        {
            use_feature
                .get_mut(b"hardening".as_slice())
                .unwrap()
                .insert(fkey("stackprotector"), Some(false));
        }
        if !(host_arch == b"amd64"
            || host_arch == b"arm64"
            || host_arch == b"armhf"
            || host_arch == b"armel")
        {
            use_feature
                .get_mut(b"hardening".as_slice())
                .unwrap()
                .insert(fkey("stackclash"), Some(false));
        }
        if cpu_is(b"ia64") || cpu_is(b"hppa") {
            use_feature
                .get_mut(b"hardening".as_slice())
                .unwrap()
                .insert(fkey("relro"), Some(false));
        }
        if !(cpu_is(b"amd64") || cpu_is(b"arm64")) {
            use_feature
                .get_mut(b"hardening".as_slice())
                .unwrap()
                .insert(fkey("branch"), Some(false));
        }
        self.set_option_value(b"hardening-branch-cpu", &cpu_s);

        let cur_level = self
            .get_option_value(b"optimize-level")
            .unwrap_or(b"")
            .to_vec();
        let level_num: i64 = String::from_utf8_lossy(&cur_level).parse().unwrap_or(0);
        if level_num == 0 {
            use_feature
                .get_mut(b"hardening".as_slice())
                .unwrap()
                .insert(fkey("fortify"), Some(false));
        }
        self.set_option_value(b"fortify-level", b"2");

        let hf_get =
            |uf: &HashMap<Vec<u8>, HashMap<Vec<u8>, Option<bool>>>, f: &str| -> Option<bool> {
                uf.get(b"hardening".as_slice())
                    .and_then(|a| a.get(fkey(f).as_slice()))
                    .copied()
                    .flatten()
            };
        if hf_get(&use_feature, "relro") == Some(false) {
            use_feature
                .get_mut(b"hardening".as_slice())
                .unwrap()
                .insert(fkey("bindnow"), Some(false));
        }
        if hf_get(&use_feature, "stackprotector") == Some(false) {
            use_feature
                .get_mut(b"hardening".as_slice())
                .unwrap()
                .insert(fkey("stackprotectorstrong"), Some(false));
        }

        let mut bareas: Vec<Vec<u8>> = builtin_feature.keys().cloned().collect();
        bareas.sort();
        for a in bareas {
            if let Some(h) = builtin_feature.get(&a) {
                for (f, v) in h {
                    self.set_builtin(&a, f, *v);
                }
            }
        }
        let mut fareas: Vec<Vec<u8>> = use_feature.keys().cloned().collect();
        fareas.sort();
        for a in fareas {
            if let Some(h) = use_feature.get(&a) {
                for (f, v) in h {
                    self.set_feature(&a, f, *v);
                }
            }
        }
    }

    /// Dpkg::Vendor::Debian::add_build_flags.
    fn add_build_flags_debian(
        &mut self,
        ctx: &mut Ctx,
        env: &mut BuildEnv,
        arch: &mut Arch,
        _db: &mut VendorDb,
    ) {
        let datadir = ArchTables::datadir();
        let compile: Vec<&[u8]> = COMPILE_FLAGS.iter().map(|f| f.as_bytes()).collect();

        let opt_level = self
            .get_option_value(b"optimize-level")
            .unwrap_or(b"")
            .to_vec();
        let mut default_flags = b"-g -O".to_vec();
        default_flags.extend_from_slice(&opt_level);
        let default_d: &[u8] = if opt_level == b"0" {
            b"-fdebug"
        } else {
            b"-frelease"
        };

        for f in &compile {
            self.append(f, &default_flags, None, false);
            let mut fb = f.to_vec();
            fb.extend_from_slice(b"_FOR_BUILD");
            self.append(&fb, &default_flags, None, false);
        }
        self.append(b"DFLAGS", default_d, None, false);
        self.append(b"DFLAGS_FOR_BUILD", default_d, None, false);

        // abi
        let abi_builtins = self.get_builtins(b"abi").cloned().unwrap_or_default();
        let builtin_lfs = abi_builtins
            .get(b"lfs".as_slice())
            .copied()
            .flatten()
            .unwrap_or(false);
        let builtin_time64 = abi_builtins
            .get(b"time64".as_slice())
            .copied()
            .flatten()
            .unwrap_or(false);
        let cc_time64 = perl_true(self.get_option_value(b"cc-abi-time64"));
        let use_lfs = self.use_feature(b"abi", b"lfs");
        let use_time64 = self.use_feature(b"abi", b"time64");

        if use_lfs && !builtin_lfs {
            self.append(
                b"CPPFLAGS",
                b"-D_LARGEFILE_SOURCE -D_FILE_OFFSET_BITS=64",
                None,
                false,
            );
        } else if !use_lfs && !builtin_lfs && cc_time64 {
            self.append(
                b"CPPFLAGS",
                b"-U_LARGEFILE_SOURCE -U_FILE_OFFSET_BITS",
                None,
                false,
            );
        }
        if use_time64 && !builtin_time64 {
            self.append(b"CPPFLAGS", b"-D_TIME_BITS=64", None, false);
        } else if !use_time64 && !builtin_time64 && cc_time64 {
            self.append(b"CPPFLAGS", b"-U_TIME_BITS", None, false);
        }

        // qa
        if self.use_feature(b"qa", b"bug-implicit-func") {
            self.append(
                b"CFLAGS",
                b"-Werror=implicit-function-declaration",
                None,
                false,
            );
        }
        if self.use_feature(b"qa", b"bug") {
            for w in ["array-bounds", "clobbered", "volatile-register-var"] {
                let mut fl = b"-Werror=".to_vec();
                fl.extend_from_slice(w.as_bytes());
                self.append(b"CFLAGS", &fl, None, false);
                self.append(b"CXXFLAGS", &fl, None, false);
            }
        }
        if self.use_feature(b"qa", b"canary") {
            let id = md5_hex(&canary_id().to_string());
            for f in ["CPPFLAGS", "CFLAGS", "OBJCFLAGS", "CXXFLAGS", "OBJCXXFLAGS"] {
                let mut fl = b"-D__DEB_CANARY_".to_vec();
                fl.extend_from_slice(f.as_bytes());
                fl.extend_from_slice(b"_");
                fl.extend_from_slice(id.as_bytes());
                fl.extend_from_slice(b"__");
                self.append(f.as_bytes(), &fl, None, false);
            }
            let mut fl = b"-Wl,-z,deb-canary-".to_vec();
            fl.extend_from_slice(id.as_bytes());
            self.append(b"LDFLAGS", &fl, None, false);
        }

        let host_arch = arch.get_host_arch(ctx, env);
        if self.use_feature(b"qa", b"framepointer") {
            if arch.tables.debarch_eq(ctx, &host_arch, b"s390x") {
                for f in &compile {
                    self.append(f, b"-mbackchain", None, false);
                }
            } else {
                for f in &compile {
                    self.append(f, b"-fno-omit-frame-pointer", None, false);
                }
            }
            if arch.tables.debarch_eq(ctx, &host_arch, b"amd64")
                || arch.tables.debarch_eq(ctx, &host_arch, b"arm64")
            {
                for f in &compile {
                    self.append(f, b"-mno-omit-leaf-frame-pointer", None, false);
                }
            }
        }

        // reproducible
        if self.use_feature(b"reproducible", b"timeless") {
            self.append(b"CPPFLAGS", b"-Wdate-time", None, false);
        }
        if self.use_feature(b"reproducible", b"fixfilepath")
            || self.use_feature(b"reproducible", b"fixdebugpath")
        {
            let build_path = self.get_option_value(b"build-path").unwrap_or(b"").to_vec();
            let mut map = if self.use_feature(b"reproducible", b"fixfilepath") {
                b"-ffile-prefix-map=".to_vec()
            } else {
                b"-fdebug-prefix-map=".to_vec()
            };
            map.extend_from_slice(&build_path);
            map.extend_from_slice(b"=.");
            for f in &compile {
                self.append(f, &map, None, false);
            }
        }

        // optimize
        if self.use_feature(b"optimize", b"lto") {
            for f in compile
                .iter()
                .chain(std::iter::once(&b"LDFLAGS".as_slice()))
            {
                self.append(f, b"-flto=auto -ffat-lto-objects", None, false);
            }
        }

        // sanitize
        if self.use_feature(b"sanitize", b"address") {
            self.append(
                b"CFLAGS",
                b"-fsanitize=address -fno-omit-frame-pointer",
                None,
                false,
            );
            self.append(
                b"CXXFLAGS",
                b"-fsanitize=address -fno-omit-frame-pointer",
                None,
                false,
            );
            self.append(b"LDFLAGS", b"-fsanitize=address", None, false);
        }
        if self.use_feature(b"sanitize", b"thread") {
            self.append(b"CFLAGS", b"-fsanitize=thread", None, false);
            self.append(b"CXXFLAGS", b"-fsanitize=thread", None, false);
            self.append(b"LDFLAGS", b"-fsanitize=thread", None, false);
        }
        if self.use_feature(b"sanitize", b"leak") {
            self.append(b"LDFLAGS", b"-fsanitize=leak", None, false);
        }
        if self.use_feature(b"sanitize", b"undefined") {
            self.append(b"CFLAGS", b"-fsanitize=undefined", None, false);
            self.append(b"CXXFLAGS", b"-fsanitize=undefined", None, false);
            self.append(b"LDFLAGS", b"-fsanitize=undefined", None, false);
        }

        // hardening
        let use_pie = self.get_feature(b"hardening", b"pie");
        let hb = self.get_builtins(b"hardening").cloned().unwrap_or_default();
        let builtin_pie = hb
            .get(b"pie".as_slice())
            .copied()
            .flatten()
            .unwrap_or(false);
        if use_pie == Some(true) && !builtin_pie {
            let mut f = b"-specs=".to_vec();
            f.extend_from_slice(&datadir);
            f.extend_from_slice(b"/pie-compile.specs");
            for fl in &compile {
                self.append(fl, &f, None, false);
            }
            let mut l = b"-specs=".to_vec();
            l.extend_from_slice(&datadir);
            l.extend_from_slice(b"/pie-link.specs");
            self.append(b"LDFLAGS", &l, None, false);
        } else if use_pie == Some(false) && builtin_pie {
            let mut f = b"-specs=".to_vec();
            f.extend_from_slice(&datadir);
            f.extend_from_slice(b"/no-pie-compile.specs");
            for fl in &compile {
                self.append(fl, &f, None, false);
            }
            let mut l = b"-specs=".to_vec();
            l.extend_from_slice(&datadir);
            l.extend_from_slice(b"/no-pie-link.specs");
            self.append(b"LDFLAGS", &l, None, false);
        }

        if self.use_feature(b"hardening", b"stackprotectorstrong") {
            for f in &compile {
                self.append(f, b"-fstack-protector-strong", None, false);
            }
        } else if self.use_feature(b"hardening", b"stackprotector") {
            for f in &compile {
                self.append(
                    f,
                    b"-fstack-protector --param=ssp-buffer-size=4",
                    None,
                    false,
                );
            }
        }
        if self.use_feature(b"hardening", b"stackclash") {
            for f in &compile {
                self.append(f, b"-fstack-clash-protection", None, false);
            }
        }
        if self.use_feature(b"hardening", b"fortify") {
            let level = self
                .get_option_value(b"fortify-level")
                .unwrap_or(b"")
                .to_vec();
            let mut fl = b"-D_FORTIFY_SOURCE=".to_vec();
            fl.extend_from_slice(&level);
            self.append(b"CPPFLAGS", &fl, None, false);
        }
        if self.use_feature(b"hardening", b"format") {
            for f in ["CFLAGS", "CXXFLAGS", "OBJCFLAGS", "OBJCXXFLAGS"] {
                self.append(
                    f.as_bytes(),
                    b"-Wformat -Werror=format-security",
                    None,
                    false,
                );
            }
        }
        if self.use_feature(b"hardening", b"relro") {
            self.append(b"LDFLAGS", b"-Wl,-z,relro", None, false);
        }
        if self.use_feature(b"hardening", b"bindnow") {
            self.append(b"LDFLAGS", b"-Wl,-z,now", None, false);
        }
        if self.use_feature(b"hardening", b"branch") {
            let cpu = self
                .get_option_value(b"hardening-branch-cpu")
                .unwrap_or(b"")
                .to_vec();
            let flag: Option<&[u8]> = if cpu == b"arm64" {
                Some(b"-mbranch-protection=standard")
            } else if cpu == b"amd64" {
                Some(b"-fcf-protection")
            } else {
                None
            };
            if let Some(fl) = flag {
                for f in &compile {
                    self.append(f, fl, None, false);
                }
            }
        }
    }

    /// Ubuntu::add_build_flags.
    fn add_build_flags_ubuntu(
        &mut self,
        ctx: &mut Ctx,
        env: &mut BuildEnv,
        arch: &mut Arch,
        db: &mut VendorDb,
    ) {
        self.add_build_flags_debian(ctx, env, arch, db);
        let compile: Vec<&[u8]> = COMPILE_FLAGS.iter().map(|f| f.as_bytes()).collect();

        self.prepend(b"LDFLAGS", b"-Wl,-Bsymbolic-functions", None, false);
        self.append(b"RUSTFLAGS", b"", None, false);
        self.append(b"RUSTFLAGS_FOR_BUILD", b"", None, false);

        if self.use_feature(b"qa", b"framepointer") {
            let host_arch = arch.get_host_arch(ctx, env);
            if arch.tables.debarch_eq(ctx, &host_arch, b"s390x") {
                self.append(b"RUSTFLAGS", b"-Ctarget-feature=+backchain", None, false);
            } else {
                self.append(b"RUSTFLAGS", b"-Cforce-frame-pointers=yes", None, false);
            }
        }

        if !self.use_feature(b"hardening", b"stackprotectorstrong")
            && !self.use_feature(b"hardening", b"stackprotector")
        {
            for f in &compile {
                self.append(f, b"-fno-stack-protector", None, false);
            }
        }
        if !self.use_feature(b"hardening", b"stackclash") {
            for f in &compile {
                self.append(f, b"-fno-stack-clash-protection", None, false);
            }
        }
        if !self.use_feature(b"hardening", b"fortify") {
            self.append(b"CPPFLAGS", b"-D_FORTIFY_SOURCE=0", None, false);
        }
        if !self.use_feature(b"hardening", b"format") {
            for f in ["CFLAGS", "CXXFLAGS", "OBJCFLAGS", "OBJCXXFLAGS"] {
                self.append(
                    f.as_bytes(),
                    b"-Wno-format -Wno-error=format-security",
                    None,
                    false,
                );
            }
        }
        if !self.use_feature(b"hardening", b"branch") {
            let cpu = self
                .get_option_value(b"hardening-branch-cpu")
                .unwrap_or(b"")
                .to_vec();
            let flag: Option<&[u8]> = if cpu == b"arm64" {
                Some(b"-mbranch-protection=none")
            } else if cpu == b"amd64" {
                Some(b"-fcf-protection=none")
            } else {
                None
            };
            if let Some(fl) = flag {
                for f in &compile {
                    self.append(f, fl, None, false);
                }
            }
        }

        // fixfilepath debugprefixmap logic
        if self.use_feature(b"reproducible", b"fixfilepath") {
            let build_path = self.get_option_value(b"build-path").unwrap_or(b"").to_vec();
            let mut stripflag = b"-fdebug-prefix-map=".to_vec();
            stripflag.extend_from_slice(&build_path);
            stripflag.extend_from_slice(b"=.");

            if env_is_some("DEB_BUILD_DEBUGPATH") {
                let dbg = env_var(b"DEB_BUILD_DEBUGPATH").unwrap_or_default();
                let mut debugprefixmap = b"-fdebug-prefix-map=".to_vec();
                debugprefixmap.extend_from_slice(&build_path);
                debugprefixmap.push(b'=');
                debugprefixmap.extend_from_slice(&dbg);
                for f in &compile {
                    self.strip(f, &stripflag, None, false);
                    self.append(f, &debugprefixmap, None, false);
                }
            } else if path_readable(b"debian/changelog") {
                let (pkgver, pkgsrc) = ubuntu_changelog_pkg(ctx);
                // $pkgver ne "" && $pkgsrc ne ""
                let pkgver_str: Option<Vec<u8>> = pkgver.as_ref().map(|v| v.as_string());
                let mut cond = true;
                // evaluate $pkgver ne ""
                match &pkgver_str {
                    Some(v) => {
                        if v.is_empty() {
                            cond = false;
                        }
                    }
                    None => {
                        let w = b"Use of uninitialized value $pkgver in string ne (cmp) at /usr/share/perl5/Dpkg/Vendor/Ubuntu.pm line 292.".to_vec();
                        ctx.perl_warn(&w);
                        cond = false; // undef ne "" → false
                    }
                }
                if cond {
                    match &pkgsrc {
                        Some(s) => {
                            if s.is_empty() {
                                cond = false;
                            }
                        }
                        None => {
                            let w = b"Use of uninitialized value $pkgsrc in string ne (cmp) at /usr/share/perl5/Dpkg/Vendor/Ubuntu.pm line 292.".to_vec();
                            ctx.perl_warn(&w);
                            cond = false;
                        }
                    }
                }
                if cond {
                    // concat: undef operands warn in order build_path, pkgsrc, pkgver
                    let mut debugprefixmap = b"-fdebug-prefix-map=".to_vec();
                    debugprefixmap.extend_from_slice(&build_path);
                    debugprefixmap.extend_from_slice(b"=/usr/src/");
                    debugprefixmap.extend_from_slice(pkgsrc.as_ref().unwrap());
                    debugprefixmap.push(b'-');
                    debugprefixmap.extend_from_slice(pkgver_str.as_ref().unwrap());
                    for f in &compile {
                        self.strip(f, &stripflag, None, false);
                        self.append(f, &debugprefixmap, None, false);
                    }
                }
            }
        }
    }
}

fn path_readable(p: &[u8]) -> bool {
    // perl -r: access(R_OK) — approximated by open-for-read success
    std::fs::File::open(Path::new(OsStr::from_bytes(p))).is_ok()
}

// ---------------------------------------------------------------------------
// canary id: md5_hex(int rand 4096)
// ---------------------------------------------------------------------------

fn canary_id() -> u64 {
    // perl rand without srand is unpredictable; any 0..4095 is valid.
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut h = RandomState::new().build_hasher();
    h.write_u64(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos() as u64)
            .unwrap_or(0),
    );
    h.write_usize(std::process::id() as usize);
    h.finish() % 4096
}

// --- minimal md5 (public-domain style implementation) ---------------------

fn md5_hex(input: &str) -> String {
    // MD5 of the ASCII decimal string.
    let mut ctx = Md5Ctx::new();
    ctx.update(input.as_bytes());
    ctx.hex()
}

struct Md5Ctx {
    state: [u32; 4],
    buf: [u8; 64],
    buflen: usize,
    total: u64,
}

const S: [u32; 64] = [
    7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9,
    14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15,
    21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
];
const K: [u32; 64] = [
    0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
    0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
    0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
    0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
    0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
    0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
    0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
    0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
];

impl Md5Ctx {
    fn new() -> Self {
        Self {
            state: [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476],
            buf: [0; 64],
            buflen: 0,
            total: 0,
        }
    }
    fn update(&mut self, mut data: &[u8]) {
        self.total += data.len() as u64;
        if self.buflen > 0 {
            let need = 64 - self.buflen;
            let take = need.min(data.len());
            self.buf[self.buflen..self.buflen + take].copy_from_slice(&data[..take]);
            self.buflen += take;
            data = &data[take..];
            if self.buflen == 64 {
                let blk = self.buf;
                self.block(&blk);
                self.buflen = 0;
            }
        }
        while data.len() >= 64 {
            let mut blk = [0u8; 64];
            blk.copy_from_slice(&data[..64]);
            self.block(&blk);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buflen = data.len();
        }
    }
    fn block(&mut self, blk: &[u8; 64]) {
        let mut m = [0u32; 16];
        for i in 0..16 {
            m[i] = u32::from_le_bytes([blk[i * 4], blk[i * 4 + 1], blk[i * 4 + 2], blk[i * 4 + 3]]);
        }
        let (mut a, mut b, mut c, mut d) =
            (self.state[0], self.state[1], self.state[2], self.state[3]);
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let tmp = d;
            d = c;
            c = b;
            b = b.wrapping_add(
                a.wrapping_add(f)
                    .wrapping_add(K[i])
                    .wrapping_add(m[g])
                    .rotate_left(S[i]),
            );
            a = tmp;
        }
        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
    }
    fn hex(mut self) -> String {
        let bitlen = self.total * 8;
        self.update(&[0x80]);
        while self.buflen != 56 {
            self.update(&[0]);
        }
        self.update(&bitlen.to_le_bytes());
        let mut out = String::new();
        for w in self.state {
            out.push_str(&format!("{:08x}", w));
        }
        out
    }
}

// ---------------------------------------------------------------------------
// Debian changelog subset (for Ubuntu fixdebugpath)
// ---------------------------------------------------------------------------

static RE_CL_HEADER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?xi-u)^(\w[-+0-9a-z.]*)\ \(([^\(\) \t]+)\)((?:\s+[-+0-9a-z.]+)+)\;(.*?)\s*$")
        .unwrap()
});
static RE_CL_TRAILER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?x-u)^\ \-\- (.*)\ <(.*)>(\ \ ?)( ((\w+)\,\s*)? (\d{1,2}\s+(\w+)\s+\d{4}\s+\d{1,2}:\d\d:\d\d\s+[-+]\d{4}) )\s*$").unwrap()
});
static RE_CL_LOCAL_VARS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i-u)^(?:;;\s*)?Local variables:").unwrap());
static RE_CL_VIM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i-u)^vim:").unwrap());
static RE_CL_RCS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?-u)^\$\w+:.*\$").unwrap());
static RE_CL_COMMENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?-u)^# ").unwrap());
static RE_CL_CCOMMENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?-u)^/\*.*\*/").unwrap());
static RE_CL_NONSPACE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?-u)\S").unwrap());
static RE_CL_HEAD_NONS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?-u)^\S").unwrap());
static RE_CL_BAD_TRAILER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?-u)^ --").unwrap());
static RE_CL_CHANGE_DATA: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?-u)^\s{2,}\S").unwrap());
static RE_CL_DATE_PARTS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?-u)^(\d{1,2})\s+(\w+)\s+(\d{4})\s+(\d{1,2}):(\d\d):(\d\d)\s+([-+])(\d{4})$")
        .unwrap()
});
static RE_CL_ANCIENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i-u)^",
        r"(?:",
        r"(?:\w+\s+\w+\s+\d{1,2} \d{1,2}:\d{1,2}:\d{1,2}\s+[\w\s]*\d{4})\s+(?:.*)\s+[<\(](?:.*)[\)>]",
        r"|",
        r"(?:\w+\s+\w+\s+\d{1,2},?\s*\d{4})\s+(?:.*)\s+[<\(](?:.*)[\)>]",
        r"|",
        r"(?:\w[-+0-9a-z.]*) \([^\(\) \t]+\)\;?",
        r"|",
        r"(?:[\w.+-]+)[- ](?:\S+) Debian (?:\S+)",
        r"|",
        r"Changes from version (?:.*) to (?:.*):",
        r"|",
        r"Changes for [\w.+-]+-[\w.+-]+:?\s*$",
        r"|",
        r"Old Changelog:\s*$",
        r"|",
        r"(?:\d+:)?\w[\w.+~-]*:?\s*$",
        r")"
    ))
    .unwrap()
});
static RE_CL_OPT_KV: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i-u)^([-0-9a-z]+)=\s*(.*\S)$").unwrap());
static RE_CL_URGENCY_VAL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i-u)^([-0-9a-z]+)((\s+.*)?)$").unwrap());
static RE_CL_XFIELD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i-u)^X[BCS]+-").unwrap());

const CL_MONTH_ABBREV: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const CL_MONTH_FULL: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const CL_WEEK_DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

#[derive(Clone)]
struct ClVersion {
    epoch: Vec<u8>,
    version: Option<Vec<u8>>,
    revision: Vec<u8>,
    no_epoch: bool,
    no_revision: bool,
}

impl ClVersion {
    fn new(s: &[u8]) -> Self {
        let s = String::from_utf8_lossy(s).into_owned();
        let (epoch, rest, no_epoch) = match s.find(':') {
            Some(i) if i + 1 < s.len() => (
                s.as_bytes()[..i].to_vec(),
                s.as_bytes()[i + 1..].to_vec(),
                false,
            ),
            _ => (b"0".to_vec(), s.as_bytes().to_vec(), true),
        };
        let rest_s = String::from_utf8_lossy(&rest).into_owned();
        let (version, revision, no_revision) = match rest_s.rfind('-') {
            Some(i) => (rest[..i].to_vec(), rest[i + 1..].to_vec(), false),
            None => (rest, b"0".to_vec(), true),
        };
        Self {
            epoch,
            version: Some(version),
            revision,
            no_epoch,
            no_revision,
        }
    }
    fn as_string(&self) -> Vec<u8> {
        let mut s = Vec::new();
        if !self.no_epoch {
            s.extend_from_slice(&self.epoch);
            s.push(b':');
        }
        if let Some(v) = &self.version {
            s.extend_from_slice(v);
        }
        if !self.no_revision {
            s.push(b'-');
            s.extend_from_slice(&self.revision);
        }
        s
    }
}

fn cl_version_check(v: &ClVersion, str_form: &[u8]) -> Result<(), String> {
    if str_form.is_empty() {
        return Err("version number cannot be empty".into());
    }
    if v.epoch.is_empty() {
        return Err("epoch part of the version number cannot be empty".into());
    }
    if v.version.as_deref().map(|x| x.is_empty()).unwrap_or(true) {
        return Err("upstream version cannot be empty".into());
    }
    if v.revision.is_empty() {
        return Err("revision cannot be empty".into());
    }
    let first_digit = v
        .version
        .as_deref()
        .and_then(|x| x.first())
        .map(|c| c.is_ascii_digit())
        .unwrap_or(false);
    if !first_digit {
        return Err("version number does not start with digit".into());
    }
    for &c in str_form {
        if !matches!(c, b'-' | b'+' | b':' | b'.' | b'~') && !c.is_ascii_alphanumeric() {
            return Err(format!(
                "version number contains illegal character '{}'",
                c as char
            ));
        }
    }
    if !v.epoch.iter().all(|c| c.is_ascii_digit()) {
        return Err(format!(
            "epoch part of the version number is not a number: '{}'",
            String::from_utf8_lossy(&v.epoch)
        ));
    }
    Ok(())
}

fn cl_strptime_ok(datestr: &str) -> bool {
    let caps = match RE_CL_DATE_PARTS.captures(datestr.as_bytes()) {
        Some(c) => c,
        None => return false,
    };
    let day: u32 = String::from_utf8_lossy(&caps[1]).parse().unwrap_or(999);
    if day > 31 {
        return false;
    }
    let month = String::from_utf8_lossy(&caps[2]).into_owned();
    if !CL_MONTH_ABBREV
        .iter()
        .any(|m| m.eq_ignore_ascii_case(&month))
    {
        return false;
    }
    let year: u32 = String::from_utf8_lossy(&caps[3]).parse().unwrap_or(0);
    if !(1900..=9999).contains(&year) {
        return false;
    }
    let hour: u32 = String::from_utf8_lossy(&caps[4]).parse().unwrap_or(99);
    let min: u32 = String::from_utf8_lossy(&caps[5]).parse().unwrap_or(99);
    let sec: u32 = String::from_utf8_lossy(&caps[6]).parse().unwrap_or(99);
    !(hour > 23 || min > 59 || sec > 59)
}

#[derive(Default)]
struct ClEntry {
    header: Option<Vec<u8>>,
    changes: Vec<Vec<u8>>,
    trailer: Option<Vec<u8>>,
    blank_after_header: Vec<Vec<u8>>,
    blank_after_changes: Vec<Vec<u8>>,
    blank_after_trailer: Vec<Vec<u8>>,
    header_source: Option<Vec<u8>>,
    header_version: Option<ClVersion>,
}

impl ClEntry {
    fn is_empty(&self) -> bool {
        self.header.is_none() && self.trailer.is_none() && self.changes.is_empty()
    }
}

/// Parse a Debian changelog (range count=1 semantics) and return the first
/// entry's (version, source). Emits parse warnings via ctx.
/// Returns Err(()) after dying inside (error paths exit).
fn ubuntu_changelog_pkg(ctx: &mut Ctx) -> (Option<ClVersion>, Option<Vec<u8>>) {
    // $pkgchangelog->load('debian/changelog')
    let file = b"debian/changelog".to_vec();
    let is_dir = Path::new("debian/changelog").is_dir();
    // perl open('<') succeeds on a directory; reads then fail EISDIR.
    let data = if is_dir {
        Vec::new()
    } else {
        match std::fs::read(Path::new("debian/changelog")) {
            Ok(d) => d,
            Err(e) => {
                ctx.set_bang(&e);
                let mut m = b"cannot read ".to_vec();
                m.extend_from_slice(&file);
                ctx.syserr(&m);
            }
        }
    };
    // parse
    let entries = cl_parse(ctx, &data, &file, is_dir);
    // close($fh) or syserr('cannot close %s')
    if is_dir {
        ctx.bang = 21;
        let mut m = b"cannot close ".to_vec();
        m.extend_from_slice(&file);
        m.extend_from_slice(b": Is a directory");
        ctx.error_die(&m);
    }
    match entries.into_iter().next() {
        Some(e) => (e.header_version, e.header_source),
        None => {
            // Can't call method "get_version" on an undefined value at Ubuntu.pm line 289.
            let mut m = b"Can't call method \"get_version\" on an undefined value at /usr/share/perl5/Dpkg/Vendor/Ubuntu.pm line 289.".to_vec();
            m.push(b'\n');
            let _ = io::stderr().write_all(&m);
            std::process::exit(ctx.die_code());
        }
    }
}

fn cl_parse_error(ctx: &mut Ctx, file: &[u8], line_nr: usize, error: &[u8], line: Option<&[u8]>) {
    let mut msg = Vec::new();
    let fs = String::from_utf8_lossy(file).into_owned();
    msg.extend_from_slice(format!("{:>20}", fs).as_bytes());
    msg.extend_from_slice(format!("(l{}): ", line_nr).as_bytes());
    msg.extend_from_slice(error);
    if let Some(l) = line {
        if l != b"0" {
            msg.extend_from_slice(b"\nLINE: ");
            msg.extend_from_slice(l);
        }
    }
    ctx.warning(&msg);
}

fn cl_parse(ctx: &mut Ctx, data: &[u8], file: &[u8], is_dir: bool) -> Vec<ClEntry> {
    let mut entries: Vec<ClEntry> = Vec::new();
    let mut expect = "first heading".to_string();
    let mut entry = ClEntry::default();
    let mut blanklines: Vec<Vec<u8>> = Vec::new();
    let mut unknowncounter = 1u32;

    // line iteration; for dir-read-fail there are no lines
    let content: &[u8] = if is_dir { b"" } else { data };
    let mut lines: Vec<&[u8]> = Vec::new();
    let mut pos = 0usize;
    while pos < content.len() {
        let start = pos;
        while pos < content.len() && content[pos] != b'\n' {
            pos += 1;
        }
        lines.push(&content[start..pos]);
        if pos < content.len() {
            pos += 1;
        }
    }

    let pre_reports = ctx.reports;
    let mut li = 0usize;
    let mut dot = 0usize;
    let mut exhausted = true;
    while li < lines.len() {
        let line = lines[li];
        li += 1;
        dot = li;
        let line_nr = li;

        if RE_CL_HEADER.is_match(line) {
            if expect != "first heading" && expect != "next heading or end of file" {
                cl_parse_error(
                    ctx,
                    file,
                    line_nr,
                    format!("found start of entry where expected {}", expect).as_bytes(),
                    Some(line),
                );
            }
            if !entry.is_empty() {
                entries.push(std::mem::take(&mut entry));
                // abort_early: range count=1 → stop after first push
                exhausted = false;
                break;
            }
            entry.header = Some(line.to_vec());
            cl_parse_header(ctx, file, &mut entry, line, line_nr);
            expect = "start of change data".to_string();
            blanklines.clear();
        } else if RE_CL_LOCAL_VARS.is_match(line) || RE_CL_VIM.is_match(line) {
            // unparsed tail; file_slurp rest — no warnings either way
            exhausted = false;
            break;
        } else if RE_CL_RCS.is_match(line)
            || RE_CL_COMMENT.is_match(line)
            || RE_CL_CCOMMENT.is_match(line)
        {
            continue;
        } else if RE_CL_ANCIENT.is_match(line) {
            // unparsed tail + possible concat warning at Debian.pm:188
            let rem = &content[pos.min(content.len())..];
            // recompute rem properly: need offset after this line
            // (we didn't track offsets; approximate via search is wrong —
            //  handled below by tracking next_pos)
            let _ = rem;
            exhausted = false;
            break;
        } else if RE_CL_HEAD_NONS.is_match(line) {
            cl_parse_error(
                ctx,
                file,
                line_nr,
                b"badly formatted heading line",
                Some(line),
            );
        } else if RE_CL_TRAILER.is_match(line) {
            if expect != "more change data or trailer" {
                cl_parse_error(
                    ctx,
                    file,
                    line_nr,
                    format!("found trailer where expected {}", expect).as_bytes(),
                    Some(line),
                );
            }
            entry.trailer = Some(line.to_vec());
            entry.blank_after_changes.extend(blanklines.clone());
            blanklines.clear();
            cl_parse_trailer(ctx, file, line, line_nr);
            expect = "next heading or end of file".to_string();
        } else if RE_CL_BAD_TRAILER.is_match(line) {
            cl_parse_error(
                ctx,
                file,
                line_nr,
                b"badly formatted trailer line",
                Some(line),
            );
        } else if RE_CL_CHANGE_DATA.is_match(line) {
            if expect != "start of change data" && expect != "more change data or trailer" {
                cl_parse_error(
                    ctx,
                    file,
                    line_nr,
                    format!("found change data where expected {}", expect).as_bytes(),
                    Some(line),
                );
                if expect == "next heading or end of file" && !entry.is_empty() {
                    entries.push(std::mem::take(&mut entry));
                    entry.header = Some(
                        format!(
                            "unknown (unknown{}) unknown; urgency=unknown",
                            unknowncounter
                        )
                        .into_bytes(),
                    );
                    unknowncounter += 1;
                }
            }
            let mut ch = blanklines.clone();
            ch.push(line.to_vec());
            entry.changes.extend(ch);
            blanklines.clear();
            expect = "more change data or trailer".to_string();
        } else if !RE_CL_NONSPACE.is_match(line) {
            if expect == "start of change data" {
                entry.blank_after_header.push(line.to_vec());
                continue;
            } else if expect == "next heading or end of file" {
                entry.blank_after_trailer.push(line.to_vec());
                continue;
            } else if expect != "more change data or trailer" {
                cl_parse_error(
                    ctx,
                    file,
                    line_nr,
                    format!("found blank line where expected {}", expect).as_bytes(),
                    None,
                );
            }
            blanklines.push(line.to_vec());
        } else {
            cl_parse_error(ctx, file, line_nr, b"unrecognized line", Some(line));
            if expect != "start of change data" && expect != "more change data or trailer" {
                let mut ch = blanklines.clone();
                ch.push(line.to_vec());
                entry.changes.extend(ch);
                blanklines.clear();
                expect = "more change data or trailer".to_string();
            }
        }
    }

    if exhausted && ctx.reports > pre_reports {
        // perl's final <$fh> readline hits EOF and resets $! to 0; any
        // earlier -t ioctl ENOTTY is wiped, so a subsequent die exits 255.
        ctx.bang = 0;
    }
    if expect != "next heading or end of file" {
        cl_parse_error(
            ctx,
            file,
            dot,
            format!("found end of file where expected {}", expect).as_bytes(),
            None,
        );
    }
    if !entry.is_empty() {
        entries.push(entry);
    }
    entries
}

fn cl_parse_header(ctx: &mut Ctx, file: &[u8], entry: &mut ClEntry, line: &[u8], line_nr: usize) {
    let caps = match RE_CL_HEADER.captures(line) {
        Some(c) => c,
        None => {
            cl_parse_error(
                ctx,
                file,
                line_nr,
                b"the header doesn't match the expected regex",
                Some(line),
            );
            return;
        }
    };
    entry.header_source = Some(caps[1].to_vec());
    let ver_bytes = caps[2].to_vec();
    let ver_str = String::from_utf8_lossy(&ver_bytes).into_owned();
    let version = ClVersion::new(&ver_bytes);
    let vstr = version.as_string();
    match cl_version_check(&version, &vstr) {
        Ok(()) => entry.header_version = Some(version),
        Err(msg) => {
            let mut e = Vec::new();
            e.extend_from_slice(b"version '");
            e.extend_from_slice(&vstr);
            e.extend_from_slice(b"' is invalid: ");
            e.extend_from_slice(msg.as_bytes());
            cl_parse_error(ctx, file, line_nr, &e, Some(line));
        }
    }
    let _ = ver_str;
    // dists + options parsing (warnings only)
    let dists = caps[3].to_vec();
    let _ = dists;
    let options = caps[4].to_vec();
    let opt_str = String::from_utf8_lossy(&options).into_owned();
    let opt_str = opt_str.trim_start().to_string();
    // split /\s*,\s*/
    let opts = perl_split_comma(opt_str.as_bytes());
    let mut seen: Vec<String> = Vec::new();
    for opt in opts {
        let caps2 = match RE_CL_OPT_KV.captures(&opt) {
            Some(c) => c,
            None => {
                let mut e = Vec::new();
                e.extend_from_slice(b"bad key-value after ';': '");
                e.extend_from_slice(&opt);
                e.push(b'\'');
                cl_parse_error(ctx, file, line_nr, &e, Some(line));
                continue;
            }
        };
        let k = field_capitalize(&String::from_utf8_lossy(&caps2[1]));
        let v = String::from_utf8_lossy(&caps2[2]).into_owned();
        if seen.contains(&k) {
            let e = format!("repeated key-value {}", k).into_bytes();
            cl_parse_error(ctx, file, line_nr, &e, Some(line));
        } else {
            seen.push(k.clone());
        }
        let mut emsg = Vec::new();
        let mut bad = false;
        if k == "Urgency" {
            if !RE_CL_URGENCY_VAL.is_match(v.as_bytes()) {
                emsg.extend_from_slice(b"badly formatted urgency value: ");
                emsg.extend_from_slice(v.as_bytes());
                bad = true;
            }
        } else if k == "Binary-Only" {
            if v != "yes" {
                emsg.extend_from_slice(b"bad binary-only value: ");
                emsg.extend_from_slice(v.as_bytes());
                bad = true;
            }
        } else if RE_CL_XFIELD.is_match(k.as_bytes()) {
        } else {
            emsg.extend_from_slice(b"unknown key-value ");
            emsg.extend_from_slice(k.as_bytes());
            bad = true;
        }
        if bad {
            cl_parse_error(ctx, file, line_nr, &emsg, Some(line));
        }
    }
}

fn cl_parse_trailer(ctx: &mut Ctx, file: &[u8], line: &[u8], line_nr: usize) {
    let caps = match RE_CL_TRAILER.captures(line) {
        Some(c) => c,
        None => {
            cl_parse_error(
                ctx,
                file,
                line_nr,
                b"the trailer doesn't match the expected regex",
                Some(line),
            );
            return;
        }
    };
    if &caps[3] != b"  " {
        cl_parse_error(
            ctx,
            file,
            line_nr,
            b"badly formatted trailer line",
            Some(line),
        );
    }
    if caps.get(5).is_some() && !CL_WEEK_DAYS.contains(&String::from_utf8_lossy(&caps[6]).as_ref())
    {
        let mut e = Vec::new();
        e.extend_from_slice(b"ignoring invalid week day '");
        e.extend_from_slice(&caps[6]);
        e.push(b'\'');
        cl_parse_error(ctx, file, line_nr, &e, Some(line));
    }
    let datestr = String::from_utf8_lossy(&caps[7]).into_owned();
    if !cl_strptime_ok(&datestr) {
        let month = String::from_utf8_lossy(&caps[8]).into_owned();
        if !CL_MONTH_ABBREV.contains(&month.as_str()) {
            if let Some(idx) = CL_MONTH_FULL.iter().position(|m| *m == month) {
                let mut e = Vec::new();
                e.extend_from_slice(b"uses full '");
                e.extend_from_slice(&caps[8]);
                e.extend_from_slice(b"' instead of abbreviated month name '");
                e.extend_from_slice(CL_MONTH_ABBREV[idx].as_bytes());
                e.push(b'\'');
                cl_parse_error(ctx, file, line_nr, &e, Some(line));
            } else {
                let mut e = Vec::new();
                e.extend_from_slice(b"invalid abbreviated month name '");
                e.extend_from_slice(&caps[8]);
                e.push(b'\'');
                cl_parse_error(ctx, file, line_nr, &e, Some(line));
            }
        }
        let mut e = Vec::new();
        e.extend_from_slice(b"cannot parse non-conformant date '");
        e.extend_from_slice(&caps[7]);
        e.push(b'\'');
        cl_parse_error(ctx, file, line_nr, &e, Some(line));
    }
}

fn field_capitalize(field: &str) -> String {
    let f = field.to_lowercase();
    let known = match f.as_str() {
        "butautomaticupgrades" => Some("ButAutomaticUpgrades"),
        "md5sum" => Some("MD5sum"),
        "no-support-for-architecture-all" => Some("No-Support-for-Architecture-all"),
        "notautomatic" => Some("NotAutomatic"),
        "sha1" => Some("SHA1"),
        "sha256" => Some("SHA256"),
        _ => None,
    };
    if let Some(k) = known {
        return k.to_string();
    }
    f.split('-')
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(first) => first.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join("-")
}

/// Dpkg::Control::Info->get_source approximation: first stanza's Source field.
fn control_first_source(data: &[u8]) -> Option<Vec<u8>> {
    // parse first stanza fields (lc keys), find 'source'
    let mut in_stanza = false;
    let mut cur_name: Option<Vec<u8>> = None;
    let mut cur_val: Vec<u8> = Vec::new();
    let mut stanza_fields: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
    let mut stanza_idx = 0usize;
    for raw in data.split(|&c| c == b'\n') {
        let mut line = raw.to_vec();
        chomp_one(&mut line);
        let trimmed_ws = line.iter().all(|c| matches!(c, b' ' | b'\t')) || line.is_empty();
        if trimmed_ws {
            if in_stanza {
                // end stanza
                if let Some(n) = cur_name.take() {
                    stanza_fields.push((n, std::mem::take(&mut cur_val)));
                }
                if stanza_idx == 0 {
                    break;
                }
                stanza_idx += 1;
                in_stanza = false;
                continue;
            }
            continue;
        }
        if line.starts_with(b" ") || line.starts_with(b"\t") {
            if let Some(n) = cur_name.clone() {
                let _ = n;
                cur_val.push(b' ');
                cur_val.extend_from_slice(line.trim_ascii_start());
            }
            continue;
        }
        if let Some(pos) = line.iter().position(|&c| c == b':') {
            let name = line[..pos].to_ascii_lowercase();
            if cur_name.is_some() {
                let n = cur_name.take().unwrap();
                stanza_fields.push((n, std::mem::take(&mut cur_val)));
            }
            cur_name = Some(name);
            let mut v = line[pos + 1..].to_vec();
            if v.first() == Some(&b' ') {
                v.remove(0);
            }
            cur_val = v;
            in_stanza = true;
        }
    }
    if let Some(n) = cur_name.take() {
        stanza_fields.push((n, cur_val));
    }
    // first stanza only? get_source returns source stanza fields — for
    // debian/control the first stanza IS the source stanza.
    for (n, v) in &stanza_fields {
        if n == b"source" {
            return Some(v.clone());
        }
    }
    None
}

// ---------------------------------------------------------------------------
// CLI
// ---------------------------------------------------------------------------

const USAGE: &str = "Usage: %s [<command>]\n\nCommands:\n  --get <flag>       output the requested flag to stdout.\n  --origin <flag>    output the origin of the flag to stdout:\n                     value is one of vendor, system, user, env.\n  --status           output a synopsis with all parameters affecting the\n                     program behavior, the resulting flags and their origin.\n  --query            like --status, but in deb822 format.\n  --query-features <area>\n                     output the status of features for the given area.\n  --list             output a list of the flags supported by the current vendor.\n  --export=(sh|make|cmdline|configure)\n                     output something convenient to import the compilation\n                     flags in a shell script, in make, or in a command line.\n  --dump             output all compilation flags with their values.\n  --help             show this help message.\n  --version          show the version.\n";

fn bfmt(s: &str) -> Vec<u8> {
    s.as_bytes().to_vec()
}

pub fn run(args: &[Vec<u8>]) -> i32 {
    let argv0 = args
        .first()
        .cloned()
        .unwrap_or_else(|| b"dpkg-buildflags".to_vec());
    let mut ctx = Ctx::new(&argv0);
    let mut env = BuildEnv::default();
    let mut arch = Arch::new();
    let mut db = VendorDb::new();

    let mut action: Option<Vec<u8>> = None;
    let mut param: Option<Vec<u8>> = None;
    let mut load_config = true;

    let mut i = 1usize;
    while i < args.len() {
        let arg = &args[i];
        i += 1;
        let arg_s = String::from_utf8_lossy(arg).into_owned();
        if arg_s == "--get" || arg_s == "--origin" || arg_s == "--query-features" {
            let cmd = arg_s.trim_start_matches('-').to_string();
            if let Some(prev) = &action {
                let mut m = b"two commands specified: --".to_vec();
                m.extend_from_slice(cmd.as_bytes());
                m.extend_from_slice(b" and --");
                m.extend_from_slice(prev);
                ctx.usageerr(&m);
            }
            action = Some(cmd.into_bytes());
            if i >= args.len() {
                let mut m = arg.clone();
                m.extend_from_slice(b" needs a parameter");
                ctx.usageerr(&m);
            }
            param = Some(args[i].clone());
            i += 1;
        } else if arg_s == "--export" || arg_s.starts_with("--export=") {
            if action.is_some() {
                let prev = action.clone().unwrap();
                let mut m = b"two commands specified: --export and --".to_vec();
                m.extend_from_slice(&prev);
                ctx.usageerr(&m);
            }
            let (ty, ok) = if arg_s == "--export" {
                ("sh".to_string(), true)
            } else {
                let v = &arg_s[9..];
                match v {
                    "sh" | "make" | "cmdline" | "configure" => (v.to_string(), true),
                    _ => (String::new(), false),
                }
            };
            if !ok {
                let mut m = b"unknown option '".to_vec();
                m.extend_from_slice(arg);
                m.push(b'\'');
                ctx.usageerr(&m);
            }
            let ty = if ty == "configure" {
                "cmdline"
            } else {
                ty.as_str()
            };
            let mut a = b"export-".to_vec();
            a.extend_from_slice(ty.as_bytes());
            action = Some(a);
        } else if matches!(arg_s.as_str(), "--list" | "--status" | "--dump" | "--query") {
            let cmd = arg_s.trim_start_matches('-').to_string();
            if let Some(prev) = &action {
                let mut m = b"two commands specified: --".to_vec();
                m.extend_from_slice(cmd.as_bytes());
                m.extend_from_slice(b" and --");
                m.extend_from_slice(prev);
                ctx.usageerr(&m);
            }
            if cmd == "list" {
                load_config = false;
            }
            action = Some(cmd.into_bytes());
        } else if arg_s == "-?" || arg_s == "--help" {
            let prog = String::from_utf8_lossy(&ctx.progname).into_owned();
            print_out(USAGE.replacen("%s", &prog, 1).as_bytes());
            return 0;
        } else if arg_s == "--version" {
            let prog = String::from_utf8_lossy(&ctx.progname).into_owned();
            print_out(&bfmt(&format!(
                "Debian {} version 1.22.6.\n\nThis is free software; see the GNU General Public License version 2 or\nlater for copying conditions. There is NO warranty.\n",
                prog
            )));
            return 0;
        } else {
            let mut m = b"unknown option '".to_vec();
            m.extend_from_slice(arg);
            m.push(b'\'');
            ctx.usageerr(&m);
        }
    }
    let action = action.unwrap_or_else(|| b"dump".to_vec());

    let mut bf = BuildFlags::new(&mut ctx, &mut env, &mut arch, &mut db);
    if load_config {
        bf.load_config(&mut ctx, &mut env, b"/etc/dpkg");
    }

    if action == b"list" {
        for f in bf.list() {
            let mut l = f;
            l.push(b'\n');
            print_out(&l);
        }
    } else if action == b"get" {
        let p = param.unwrap_or_default();
        if !bf.has(&p) {
            return 1;
        }
        let mut o = bf.get(&p).unwrap_or(b"").to_vec();
        o.push(b'\n');
        print_out(&o);
    } else if action == b"origin" {
        let p = param.unwrap_or_default();
        if !bf.has(&p) {
            return 1;
        }
        let mut o = bf.get_origin(&p).unwrap_or(b"").to_vec();
        o.push(b'\n');
        print_out(&o);
    } else if action == b"query-features" {
        let p = param.unwrap_or_default();
        if !bf.has_features(&p) {
            return 1;
        }
        let features = bf.get_features(&p).cloned().unwrap_or_default();
        let builtins = bf.get_builtins(&p).cloned().unwrap_or_default();
        let mut keys: Vec<Vec<u8>> = features.keys().cloned().collect();
        keys.sort();
        for (para, f) in keys.into_iter().enumerate() {
            if para > 0 {
                print_out(b"\n");
            }
            print_out(b"Feature: ");
            print_out(&f);
            print_out(b"\nEnabled: ");
            let fv = features.get(&f).copied().flatten();
            let bv = builtins.get(&f).copied().flatten();
            let eff = fv.or(bv).unwrap_or(false);
            print_out(if eff { b"yes\n" } else { b"no\n" });
            if builtins.contains_key(&f) {
                print_out(b"Builtin: ");
                print_out(if bv.unwrap_or(false) {
                    b"yes\n"
                } else {
                    b"no\n"
                });
            }
        }
    } else if action.starts_with(b"export-") {
        let etype = &action[7..];
        for f in bf.list() {
            if !f.first().map(|c| c.is_ascii_uppercase()).unwrap_or(false) {
                continue;
            }
            let value = bf.get(&f).unwrap_or(b"").to_vec();
            match etype {
                b"sh" => {
                    // s/"/\"/g is a no-op in perl
                    let mut l = b"export ".to_vec();
                    l.extend_from_slice(&f);
                    l.extend_from_slice(b"=\"");
                    l.extend_from_slice(&value);
                    l.extend_from_slice(b"\"\n");
                    print_out(&l);
                }
                b"make" => {
                    // s/\$/\$\$/g
                    let mut v2 = Vec::new();
                    for &c in &value {
                        if c == b'$' {
                            v2.extend_from_slice(b"$$");
                        } else {
                            v2.push(c);
                        }
                    }
                    let mut l = b"export ".to_vec();
                    l.extend_from_slice(&f);
                    l.extend_from_slice(b" := ");
                    l.extend_from_slice(&v2);
                    l.push(b'\n');
                    print_out(&l);
                }
                _ => {
                    // cmdline
                    let mut l = Vec::new();
                    l.extend_from_slice(&f);
                    l.extend_from_slice(b"=\"");
                    l.extend_from_slice(&value);
                    l.extend_from_slice(b"\" ");
                    print_out(&l);
                }
            }
        }
    } else if action == b"dump" {
        for f in bf.list() {
            let mut l = f.clone();
            l.push(b'=');
            l.extend_from_slice(bf.get(&f).unwrap_or(&[]));
            l.push(b'\n');
            print_out(&l);
        }
    } else if action == b"query" {
        // Vendor line
        let vendor = db
            .get_current_vendor(&mut ctx, &mut env)
            .unwrap_or_default();
        let mut l = b"Vendor: ".to_vec();
        l.extend_from_slice(if vendor.is_empty() {
            b"undefined"
        } else {
            &vendor
        });
        l.push(b'\n');
        print_out(&l);
        print_out(b"Environment:\n");
        for ev in env.list_accessed() {
            if let Some(v) = env_os(&ev) {
                print_out(b" ");
                print_out(&ev);
                print_out(b"=");
                print_out(&v);
                print_out(b"\n");
            }
        }
        let mut areas = bf.get_feature_areas();
        areas.sort();
        for a in areas {
            print_out(b"\n");
            print_out(b"Area: ");
            print_out(&a);
            print_out(b"\nFeatures:\n");
            if let Some(features) = bf.get_features(&a) {
                let mut keys: Vec<Vec<u8>> = features.keys().cloned().collect();
                keys.sort();
                let builtins = bf.get_builtins(&a).cloned().unwrap_or_default();
                for f in keys {
                    let fv = features.get(&f).copied().flatten();
                    let bv = builtins.get(&f).copied().flatten();
                    let eff = fv.or(bv).unwrap_or(false);
                    print_out(b" ");
                    print_out(&f);
                    print_out(b"=");
                    print_out(if eff { b"yes\n" } else { b"no\n" });
                }
            }
            print_out(b"Builtins:\n");
            if let Some(builtins) = bf.get_builtins(&a) {
                let mut keys: Vec<Vec<u8>> = builtins.keys().cloned().collect();
                keys.sort();
                for f in keys {
                    let bv = builtins.get(&f).copied().flatten().unwrap_or(false);
                    print_out(b" ");
                    print_out(&f);
                    print_out(b"=");
                    print_out(if bv { b"yes\n" } else { b"no\n" });
                }
            }
        }
        for f in bf.list() {
            print_out(b"\n");
            print_out(b"Flag: ");
            print_out(&f);
            print_out(b"\nValue: ");
            print_out(bf.get(&f).unwrap_or(b""));
            print_out(b"\nOrigin: ");
            let origin = bf.get_origin(&f).unwrap_or(b"").to_vec();
            let mut o = origin;
            if bf.is_maintainer_modified(&f) {
                o.extend_from_slice(b"+maintainer");
            }
            print_out(&o);
            print_out(b"\n");
        }
    } else if action == b"status" {
        for ev in env.list_accessed() {
            if let Some(v) = env_os(&ev) {
                let mut m = b"environment variable ".to_vec();
                m.extend_from_slice(&ev);
                m.push(b'=');
                m.extend_from_slice(&v);
                ctx.status(&m);
            }
        }
        let vendor = db
            .get_current_vendor(&mut ctx, &mut env)
            .unwrap_or_default();
        let mut m = b"vendor is ".to_vec();
        m.extend_from_slice(if vendor.is_empty() {
            b"undefined"
        } else {
            &vendor
        });
        ctx.status(&m);
        let mut areas = bf.get_feature_areas();
        areas.sort();
        for a in areas {
            let mut fs = Vec::new();
            if let Some(features) = bf.get_features(&a) {
                let mut keys: Vec<Vec<u8>> = features.keys().cloned().collect();
                keys.sort();
                let builtins = bf.get_builtins(&a).cloned().unwrap_or_default();
                for f in keys {
                    let fv = features.get(&f).copied().flatten();
                    let bv = builtins.get(&f).copied().flatten();
                    let eff = fv.or(bv).unwrap_or(false);
                    fs.push(b' ');
                    fs.extend_from_slice(&f);
                    fs.extend_from_slice(b"=");
                    fs.extend_from_slice(if eff { b"yes" } else { b"no" });
                }
            }
            let mut m = a.clone();
            m.extend_from_slice(b" features:");
            m.extend_from_slice(&fs);
            ctx.status(&m);
            let mut bs = Vec::new();
            if let Some(builtins) = bf.get_builtins(&a) {
                let mut keys: Vec<Vec<u8>> = builtins.keys().cloned().collect();
                keys.sort();
                for f in keys {
                    let bv = builtins.get(&f).copied().flatten().unwrap_or(false);
                    bs.push(b' ');
                    bs.extend_from_slice(&f);
                    bs.extend_from_slice(b"=");
                    bs.extend_from_slice(if bv { b"yes" } else { b"no" });
                }
            }
            let mut m = a.clone();
            m.extend_from_slice(b" builtins:");
            m.extend_from_slice(&bs);
            ctx.status(&m);
        }
        for f in bf.list() {
            let mut m = f.clone();
            m.extend_from_slice(b" [");
            m.extend_from_slice(bf.get_origin(&f).unwrap_or(b""));
            if bf.is_maintainer_modified(&f) {
                m.extend_from_slice(b"+maintainer");
            }
            m.extend_from_slice(b"]: ");
            m.extend_from_slice(bf.get(&f).unwrap_or(b""));
            ctx.status(&m);
        }
    }
    0
}
