//! The same Lua checks, run natively (`cargo run --bin native-checks`) and in
//! the browser (`run_checks` from JavaScript), so their outputs can be diffed.

use mlua::prelude::*;
use naive_sim::scripting::ScriptRuntime;

/// (name, Lua source). Each returns a value or raises an error; the check's
/// output is `ok: <value>` or `err: <message>`.
pub const CHECKS: &[(&str, &str)] = &[
    ("arithmetic", "return 1 + 2 * 3 // 2"),
    (
        "number formatting",
        "return tostring(0.1) .. ' ' .. tostring(1/3) .. ' ' .. tostring(2^63) .. ' ' .. \
         string.format('%5.2f|%d|%x|%g|%q', 3.14159, 42, 255, 1e20, 0.1)",
    ),
    ("number parsing", "return tonumber('0x1p4') + tonumber('  1e-3 ') + tonumber('12.5')"),
    ("pcall of error", "local ok, e = pcall(error, 'boom') return tostring(ok) .. ' ' .. e"),
    ("uncaught error", "error('uncaught from Lua')"),
    (
        "error from a Rust library function",
        "local ok, e = pcall(string.find, 'abc', '(') return tostring(ok) .. ' ' .. tostring(e)",
    ),
    (
        "Lua error through a Rust callback",
        "local ok, e = pcall(function() \
           return string.gsub('aaa', 'a', function() error('inner', 0) end) \
         end) return tostring(ok) .. ' ' .. tostring(e)",
    ),
    (
        "error in a sort comparator",
        "local t = {3, 1, 2} local ok, e = pcall(table.sort, t, function() error('cmp', 0) end) \
         return tostring(ok) .. ' ' .. e",
    ),
    ("patterns", "return string.gsub('hello world', '(%w+)', '<%1>') .. string.match('k=v', '(%w)=(%w)')"),
    ("utf8 and tables", "local t = {} for c in utf8.codes('héllo') do t[#t+1] = c end return table.concat(t, ',')"),
    ("load text chunk", "return load('return 40 + 2')()"),
    ("binary chunks refused", "return load(string.dump and string.dump(print) or '\\27Lua')"),
    ("CPU limit", "while true do end"),
    ("CPU limit inside pcall", "local ok, e = pcall(function() while true do end end) return tostring(ok)"),
    ("memory limit", "local t = {} for i = 1, 64 do t[i] = string.rep('x', 2^22) .. i end return #t"),
    (
        "fib(27)",
        "local function fib(n) if n < 2 then return n end return fib(n-1) + fib(n-2) end \
         return fib(27)",
    ),
];

fn show(value: &LuaValue) -> String {
    match value {
        LuaValue::String(s) => s.to_string_lossy().to_string(),
        LuaValue::Integer(i) => i.to_string(),
        LuaValue::Number(n) => format!("{n:?}"),
        LuaValue::Boolean(b) => b.to_string(),
        LuaValue::Nil => "nil".into(),
        other => other.type_name().to_string(),
    }
}

/// Run every check on a fresh runtime; one JSON object per check, with the
/// time it took in milliseconds.
pub fn run_all() -> String {
    let mut results = Vec::new();
    for (name, source) in CHECKS {
        let runtime = ScriptRuntime::new();
        let started = web_time::Instant::now();
        let result = runtime.run_limited(|| runtime.lua.load(*source).set_name(*name).eval::<LuaMultiValue>());
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        let output = match result {
            Ok(values) => format!(
                "ok: {}",
                values.iter().map(show).collect::<Vec<_>>().join(" ")
            ),
            Err(e) => {
                let limit = runtime
                    .limit_exceeded(Some(&e))
                    .map(|l| format!(" [{}]", runtime.describe_limit(l)))
                    .unwrap_or_default();
                format!("err: {}{limit}", e.to_string().lines().next().unwrap_or(""))
            }
        };
        results.push(serde_json::json!({"name": name, "output": output, "ms": (ms * 10.0).round() / 10.0}));
    }
    serde_json::to_string_pretty(&results).unwrap()
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn run_checks() -> String {
    run_all()
}
