//! Turns the TV bundle's WebAssembly into plain JavaScript that starts fast on
//! old TVs. Used by `cargo xtask web-tv` (see `web_tv.rs`).
//!
//! Why: a 2020 LG (webOS 5.6, Chromium 68) compiles a whole WebAssembly module
//! before running any of it and can't save the result. For Lumara that took 18
//! seconds at every start (measured on a 65UN6950ZUA, 2026-12-26). The same
//! engine compiles JavaScript one function at a time, when it's first called.
//!
//! How:
//! 1. Binaryen's `wasm2js` translates the module. [`wrap`] turns its output,
//!    an ES module, into one classic script that waits to be started.
//! 2. esbuild minifies that script.
//! 3. [`split`] moves the text of every larger function out to a text file and
//!    leaves a stub that loads it on first call. Without this the engine reads
//!    through all 9 MB of script first, which took 5 of the 10 seconds.
//!
//! The result is three files, [`APP_JS`], [`CODE_TXT`] and [`DATA_BIN`], which
//! `lumara.js` (from `crates/lumara-app/tv/boot-script.js`) loads and starts.
//!
//! Both steps edit generated text, so each one insists on finding exactly what
//! it expects: a new Binaryen or esbuild that writes something else stops the
//! build instead of producing an app that breaks on a TV.

use sha2::Digest as _;

/// The stubs and small functions, a classic script that sets `window.lumaraApp`.
pub const APP_JS: &str = "lumara-app.js";
/// The text of the larger functions, one after another.
pub const CODE_TXT: &str = "lumara-code.txt";
/// The app's constant data, copied into its memory at the start.
pub const DATA_BIN: &str = "lumara-data.bin";

/// Functions shorter than this stay in the script: a stub is about 60
/// characters, so moving them out would save the engine nothing.
const MIN_MOVED: usize = 160;

/// Memory reserved at the start, in 64 KB pages (16 MB). Growing means copying
/// everything into a new buffer, and the app asks for one page at a time, so
/// it gets room up front and then doubles. Unused room costs no real memory
/// until it's written to.
const RESERVED_PAGES: usize = 256;

/// What [`wrap`] makes of `wasm2js` output.
pub struct Wrapped {
    /// A classic script, ready for esbuild.
    pub script: String,
    /// Contents of [`DATA_BIN`].
    pub data: Vec<u8>,
    /// Modules the app imports functions from, as written in the WebAssembly
    /// (`./lumara_bg.js`, `./snippets/...`). The boot script must supply them.
    pub imports: Vec<String>,
}

/// Turns `wasm2js` output into a script that sets
/// `window.lumaraApp = { start(imports), data, code, table }`.
pub fn wrap(module: &str) -> Result<Wrapped, String> {
    // The Windows build of wasm2js ends lines with \r\n.
    let module = module.replace("\r\n", "\n");
    // Everything after this line only runs the app and exports its functions.
    let (body, _) = module
        .split_once("\nvar retasmFunc = asmFunc(")
        .ok_or("wasm2js output has no start call")?;

    let mut imports = Vec::new();
    let mut rest = body;
    while let Some(after) = rest.strip_prefix("import * as ") {
        let (line, tail) = after.split_once('\n').ok_or("wasm2js output is cut off")?;
        let path = line.split('\'').nth(1).ok_or("unreadable import")?;
        imports.push(path.to_string());
        rest = tail;
    }

    // Constant data arrives as thousands of base64 strings. One binary file is
    // smaller and needs no decoding on the TV.
    let from = rest
        .find("  var base64ReverseLookup")
        .ok_or("wasm2js output has no data section")?;
    let segments = from
        + rest[from..]
            .find("function initActiveSegments(imports) {\n")
            .ok_or("wasm2js output has no data segments")?;
    let to = segments
        + rest[segments..]
            .find("\n}\n")
            .ok_or("wasm2js data segments never end")?
        + 3;
    let (base, data) = data_image(&rest[segments..to])?;

    let mut script = String::with_capacity(rest.len());
    script
        .push_str("(function () {\n'use strict';\nvar app = window.lumaraApp = { loaded: {}, ready: {}, used: [] };\n");
    script.push_str(&rest[..from]);
    script.push_str(&format!(
        "function initActiveSegments() {{ bufferView.set(app.data, {base}); app.data = null; }}\n"
    ));
    script.push_str(&rest[to..]);
    script.push_str("\napp.start = asmFunc;\n})();\n");

    let script = roomy_memory(&script)?;
    // The loader swaps loaded functions into the table indirect calls go through.
    let table = "\n var FUNCTION_TABLE = [";
    let at = find_once(&script, table)?;
    let end = at
        + script[at..]
            .find("];\n")
            .ok_or("unreadable function table")?
        + 3;
    Ok(Wrapped {
        script: format!(
            "{} app.table = FUNCTION_TABLE;\n{}",
            &script[..end],
            &script[end..]
        ),
        data,
        imports,
    })
}

/// Replaces the memory code: spare room (see [`RESERVED_PAGES`]), and the old
/// buffer is detached on growth. WebAssembly does that, and wasm-bindgen's
/// glue notices growth by it; otherwise it would keep writing to the old copy.
fn roomy_memory(script: &str) -> Result<String, String> {
    let open = " var buffer = new ArrayBuffer(";
    let at = find_once(script, open)? + open.len();
    let digits = script[at..].find(");\n").ok_or("unreadable memory size")?;
    let bytes: usize = script[at..at + digits]
        .parse()
        .map_err(|_| "unreadable memory size")?;
    let pages = bytes >> 16;
    let reserved = pages.max(RESERVED_PAGES);
    let script = format!(
        "{}{}{}",
        &script[..at],
        reserved << 16,
        &script[at + digits..]
    )
    .replacen(open, &format!(" var pages = {pages};\n{open}"), 1);

    let size = find_once(&script, " function __wasm_memory_size() {\n")?;
    let end = size
        + script[size..]
            .find("\n return {\n  \"memory\"")
            .ok_or("wasm2js output exports no memory")?;
    // All views the generated code uses; a new one here must be renewed too.
    let views = script[..size].matches("Array(buffer);\n").count();
    if views != 8 {
        return Err(format!("expected 8 views of the memory, found {views}"));
    }
    let grow = " function __wasm_memory_size() { return pages; }
 function __wasm_memory_grow(more) {
  var old = pages, wanted = old + (more | 0);
  if (wanted < old || wanted >= 65536) return -1;
  if (wanted * 65536 > buffer.byteLength) {
   var next;
   try { next = new ArrayBuffer(Math.min(Math.max(wanted, old * 2), 65535) * 65536); }
   catch (e) { return -1; }
   new Uint8Array(next).set(HEAPU8);
   HEAP8 = new Int8Array(next);
   HEAP16 = new Int16Array(next);
   HEAP32 = new Int32Array(next);
   HEAPU8 = new Uint8Array(next);
   HEAPU16 = new Uint16Array(next);
   HEAPU32 = new Uint32Array(next);
   HEAPF32 = new Float32Array(next);
   HEAPF64 = new Float64Array(next);
   bufferView = HEAPU8;
   new MessageChannel().port1.postMessage(null, [buffer]);
   buffer = next;
  }
  pages = wanted;
  return old;
 }
";
    Ok(format!("{}{grow}{}", &script[..size], &script[end..]))
}

/// Reads the `base64DecodeToExistingUint8Array(bufferView, <offset>, "...")`
/// lines into one block: its address and contents. Gaps are zero, as memory is
/// at the start.
fn data_image(segments: &str) -> Result<(usize, Vec<u8>), String> {
    let mut parts = Vec::new();
    for line in segments.lines().skip(1) {
        let Some(call) = line
            .trim()
            .strip_prefix("base64DecodeToExistingUint8Array(bufferView, ")
        else {
            if line == "}" {
                break;
            }
            return Err(format!("unexpected data line: {:.80}", line));
        };
        let (offset, text) = call.split_once(", \"").ok_or("unreadable data line")?;
        let offset: usize = offset.parse().map_err(|_| "unreadable data address")?;
        let text = text.strip_suffix("\");").ok_or("unreadable data line")?;
        parts.push((offset, base64(text)?));
    }
    let base = parts.iter().map(|p| p.0).min().ok_or("no constant data")?;
    let end = parts.iter().map(|p| p.0 + p.1.len()).max().unwrap_or(base);
    let mut image = vec![0; end - base];
    for (offset, bytes) in parts {
        image[offset - base..offset - base + bytes.len()].copy_from_slice(&bytes);
    }
    Ok((base, image))
}

/// Decodes standard, padded base64.
fn base64(text: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut count) = (0u32, 0);
    for c in text.trim_end_matches('=').bytes() {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return Err("constant data isn't base64".into()),
        };
        bits = bits << 6 | u32::from(value);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
            bits &= (1 << count) - 1;
        }
    }
    Ok(out)
}

/// Moves larger functions out of the minified script. Returns the script that
/// stays ([`APP_JS`]) and the moved text ([`CODE_TXT`]).
///
/// The loader sits inside the app's own function and uses a direct `eval`, so
/// loaded functions see the same variables as before. The TV page's policy
/// already allows eval (Chromium before 95 needs that for WebAssembly), and
/// the text only ever comes from the package.
pub fn split(minified: &str) -> Result<(String, String), String> {
    if !minified.contains("\"use strict\"") {
        return Err("the minified script lost its strict mode".into());
    }
    // The app writes only ASCII; then text positions are the same in Rust
    // (bytes) and JavaScript (UTF-16 units).
    if !minified.is_ascii() {
        return Err("the minified script isn't plain ASCII".into());
    }
    let functions = app_functions(minified)?;
    let first = functions.first().ok_or("no functions found")?.start;
    let mut script = String::with_capacity(minified.len() / 4);
    let mut code = String::with_capacity(minified.len());
    let mut at = first;
    script.push_str(&minified[..first]);
    // esbuild's short names never look like these. `used` and `prepare` are for
    // crates/lumara-app/tv/warm.js, which gets last time's parts ready early.
    script.push_str(
        "function lumaraLoad(stub,from,length){\
         var a=window.lumaraApp,f=a.loaded[from];if(f)return f;\
         f=a.loaded[from]=a.ready[from]||eval(a.code.substr(from,length));\
         a.used.push(from,length);\
         if(!a.slots){a.slots=new Map;a.table.forEach(function(t,i){\
         if(t){var s=a.slots.get(t);s?s.push(i):a.slots.set(t,[i])}})}\
         (a.slots.get(stub)||[]).forEach(function(i){a.table[i]=f});return f}\
         window.lumaraApp.prepare=function(from,length){var a=window.lumaraApp;\
         a.loaded[from]||a.ready[from]||(a.ready[from]=eval(a.code.substr(from,length)))};",
    );
    for f in functions {
        let text = &minified[f.start..f.end];
        // Memory growth replaces shared variables and is rare: leave it alone.
        if text.len() < MIN_MOVED || text.contains("ArrayBuffer") {
            continue;
        }
        script.push_str(&minified[at..f.start]);
        let (name, args) = (f.name, f.args);
        script.push_str(&format!(
            "function {name}({args}){{return({name}=lumaraLoad({name},{},{}))({args})}}",
            code.len(),
            text.len() + 2
        ));
        // Parentheses make it an expression, so eval returns the function.
        code.push('(');
        code.push_str(text);
        code.push(')');
        at = f.end;
    }
    if code.is_empty() {
        return Err("no function was large enough to move".into());
    }
    script.push_str(&minified[at..]);
    // Which build this is, for notes about its code that outlive the app.
    let build = sha2::Sha256::digest(code.as_bytes());
    let build: String = build[..8].iter().map(|b| format!("{b:02x}")).collect();
    script.push_str(&format!("\nwindow.lumaraApp.build=\"{build}\";\n"));
    Ok((script, code))
}

/// A function in the minified script, by position.
struct Function<'a> {
    start: usize,
    end: usize,
    name: &'a str,
    args: &'a str,
}

/// The app's functions: all those directly inside `asmFunc`, found as the
/// nesting level that holds the most functions.
fn app_functions(js: &str) -> Result<Vec<Function<'_>>, String> {
    let bytes = js.as_bytes();
    let mut found: Vec<(usize, Function)> = Vec::new();
    let mut open: Vec<(usize, Function)> = Vec::new();
    let (mut depth, mut i) = (0usize, 0);
    while i < bytes.len() {
        match bytes[i] {
            quote @ (b'"' | b'\'' | b'`') => {
                i += 1;
                while i < bytes.len() && bytes[i] != quote {
                    i += if bytes[i] == b'\\' { 2 } else { 1 };
                }
            }
            b'{' => depth += 1,
            b'}' => {
                depth = depth.checked_sub(1).ok_or("unbalanced braces")?;
                if open.last().is_some_and(|o| o.0 == depth)
                    && let Some((level, mut f)) = open.pop()
                {
                    f.end = i + 1;
                    found.push((level, f));
                }
            }
            b'f' if js[i..].starts_with("function ")
                && (i == 0 || !is_name(bytes[i - 1]) && bytes[i - 1] != b'.') =>
            {
                let head = &js[i + "function ".len()..];
                let brace = head.find('{').ok_or("a function without a body")?;
                if let Some((name, args)) = head[..brace]
                    .strip_suffix(')')
                    .and_then(|h| h.split_once('('))
                    .filter(|(n, a)| {
                        n.bytes().all(is_name) && a.bytes().all(|c| is_name(c) || c == b',')
                    })
                {
                    open.push((
                        depth,
                        Function {
                            start: i,
                            end: 0,
                            name,
                            args,
                        },
                    ));
                }
                i += "function ".len() + brace;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    if depth != 0 || !open.is_empty() {
        return Err("unbalanced braces".into());
    }
    let mut levels = std::collections::BTreeMap::new();
    for (level, _) in &found {
        *levels.entry(*level).or_insert(0usize) += 1;
    }
    let level = levels.iter().max_by_key(|l| l.1).map(|l| *l.0);
    let mut functions: Vec<_> = found
        .into_iter()
        .filter(|f| Some(f.0) == level)
        .map(|f| f.1)
        .collect();
    functions.sort_by_key(|f| f.start);
    Ok(functions)
}

/// A byte that can be part of a JavaScript name.
fn is_name(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'$'
}

/// The position of `what`, which must be there exactly once.
fn find_once(text: &str, what: &str) -> Result<usize, String> {
    let mut all = text.match_indices(what);
    match (all.next(), all.next()) {
        (Some((at, _)), None) => Ok(at),
        _ => Err(format!("expected one {what:?} in wasm2js output")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shape of wasm2js 129 output, cut down to one of each thing [`wrap`]
    /// looks for.
    fn translated() -> String {
        let views: String = [
            "HEAP8 = new Int8",
            "HEAP16 = new Int16",
            "HEAP32 = new Int32",
            "HEAPU8 = new Uint8",
            "HEAPU16 = new Uint16",
            "HEAPU32 = new Uint32",
            "HEAPF32 = new Float32",
            "HEAPF64 = new Float64",
        ]
        .iter()
        .map(|v| format!(" var {v}Array(buffer);\n"))
        .collect();
        format!(
            "import * as $_a_js from './a.js';\nimport * as $_b_js from './snippets/b.js';\n\n  var bufferView;\n  var base64ReverseLookup = new Uint8Array(123);\nfunction initActiveSegments(imports) {{\n  base64DecodeToExistingUint8Array(bufferView, 1030, \"THVt\");\n  base64DecodeToExistingUint8Array(bufferView, 1024, \"YXI=\");\n}}\n\nfunction asmFunc(imports) {{\n var buffer = new ArrayBuffer(1900544);\n{views} function $0() {{\n }}\n \n bufferView = HEAPU8;\n initActiveSegments(imports);\n var FUNCTION_TABLE = [null, $0];\n function __wasm_memory_size() {{\n  return buffer.byteLength >> 16;\n }}\n \n return {{\n  \"memory\": 1\n }};\n}}\n\nvar retasmFunc = asmFunc({{\n}});\nexport var memory = retasmFunc.memory;\n"
        )
    }

    #[test]
    fn wrapping_keeps_the_app_and_lifts_out_its_data() {
        let w = wrap(&translated()).unwrap();
        assert_eq!(w.imports, ["./a.js", "./snippets/b.js"]);
        let windows = wrap(&translated().replace('\n', "\r\n")).unwrap();
        assert_eq!(windows.script, w.script);
        assert_eq!(w.data, b"ar\0\0\0\0Lum");
        assert!(w.script.contains("bufferView.set(app.data, 1024)"));
        assert!(w.script.contains("app.table = FUNCTION_TABLE;"));
        for gone in ["import *", "export ", "base64", "retasmFunc"] {
            assert!(!w.script.contains(gone), "{gone}");
        }
    }

    #[test]
    fn memory_starts_with_spare_room_but_reports_its_real_size() {
        let w = wrap(&translated()).unwrap();
        assert!(w.script.contains(" var pages = 29;"));
        assert!(w.script.contains("new ArrayBuffer(16777216);"));
    }

    #[test]
    fn unknown_converter_output_stops_the_build() {
        assert!(wrap("export var x = 1;").is_err());
        // A ninth view would keep pointing at the old memory after it grows.
        let extra = translated().replace(
            " var HEAPF64",
            " var HEAP64 = new BigInt64Array(buffer);\n var HEAPF64",
        );
        assert!(wrap(&extra).is_err());
    }

    #[test]
    fn base64_matches_known_values() {
        for (text, bytes) in [("", ""), ("Zg==", "f"), ("Zm8=", "fo"), ("Zm9v", "foo")] {
            assert_eq!(base64(text).unwrap(), bytes.as_bytes());
        }
        assert_eq!(base64("+/8=").unwrap(), [0xfb, 0xff]);
        assert!(base64("a b").is_err());
    }

    #[test]
    fn large_functions_move_out_and_small_ones_stay() {
        let long = format!("function b(d,e){{return d+\"}}\"+\"{}\"}}", "x".repeat(200));
        let grow = format!("function g(){{new ArrayBuffer(1);\"{}\"}}", "y".repeat(200));
        let js = format!(
            "(function(){{\"use strict\";var z={{}};z.start=function(t){{function a(){{return 1}}{long}{grow}function c(){{return b(1,2)}}return{{c}}}}}})();"
        );
        let (script, code) = split(&js).unwrap();
        assert_eq!(code, format!("({long})"));
        assert!(script.contains(&format!(
            "function b(d,e){{return(b=lumaraLoad(b,0,{}))(d,e)}}",
            long.len() + 2
        )));
        for kept in ["function a(){return 1}", grow.as_str(), "return{c}"] {
            assert!(script.contains(kept), "{kept}");
        }
        // Everything is still there: putting the text back gives the input.
        let stub = script.find("function b(").unwrap();
        let after = script[stub..].find("}").unwrap() + stub + 1;
        let whole = format!("{}{long}{}", &script[..stub], &script[after..]);
        let loader = whole.find("function lumaraLoad").unwrap();
        let end = whole.find("function a()").unwrap();
        let tail = whole.find("\nwindow.lumaraApp.build=").unwrap();
        assert_eq!(format!("{}{}", &whole[..loader], &whole[end..tail]), js);
    }

    #[test]
    fn a_script_that_lost_strict_mode_is_refused() {
        assert!(split("(function(){function a(){}})()").is_err());
    }
}
