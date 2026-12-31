//! Sandboxed WebAssembly plugin execution powered by `wasmi` (MIT OR Apache-2.0).
//!
//! Why `wasmi` instead of `wasmtime`?
//! - Pure-Rust interpreter: zero Cranelift JIT bloat and zero `PROT_EXEC` SELinux issues on Android.
//! - Deterministic fuel metering (`Config::consume_fuel`) traps infinite loops with `OutOfFuel`.
//! - Hard linear-memory cap (`StoreLimitsBuilder`) prevents runaway allocations.
//! - Zero ambient WASI/filesystem/network/shell authority.

use unify_types::UnifyError;
use wasmi::{Config, Engine, Linker, Module, Store, StoreLimits, StoreLimitsBuilder, TypedFunc};

#[derive(Clone, Debug)]
pub struct WasmLimits {
    pub max_fuel: u64,
    pub max_memory_bytes: usize,
}

impl Default for WasmLimits {
    fn default() -> Self {
        Self {
            max_fuel: 100_000,
            max_memory_bytes: 1024 * 1024, // 1 MiB
        }
    }
}

struct SandboxState {
    limits: StoreLimits,
}

/// Validates and executes untrusted WebAssembly modules inside a fuel-metered,
/// memory-bounded `wasmi` sandbox with zero ambient host privileges.
pub struct WasmPluginRuntime {
    engine: Engine,
    limits: WasmLimits,
}

impl WasmPluginRuntime {
    pub fn new(limits: WasmLimits) -> Self {
        let mut config = Config::default();
        config.consume_fuel(true);
        let engine = Engine::new(&config);
        Self { engine, limits }
    }

    /// Validates a WebAssembly binary against module format rules without executing it.
    pub fn validate(&self, wasm_bytes: &[u8]) -> Result<(), UnifyError> {
        Module::new(&self.engine, wasm_bytes)
            .map(|_| ())
            .map_err(|e| UnifyError::InvalidArgument(format!("invalid wasm plugin: {e}")))
    }

    /// Calls an exported `(i32, i32) -> i32` function inside the sandbox, returning
    /// `(result, fuel_consumed)`. Traps infinite loops and memory overruns cleanly.
    pub fn call_i32_binary(
        &self,
        wasm_bytes: &[u8],
        export_name: &str,
        a: i32,
        b: i32,
    ) -> Result<(i32, u64), UnifyError> {
        let module = Module::new(&self.engine, wasm_bytes)
            .map_err(|e| UnifyError::InvalidArgument(format!("invalid wasm plugin: {e}")))?;
        let store_limits = StoreLimitsBuilder::new()
            .memory_size(self.limits.max_memory_bytes)
            .instances(1)
            .tables(2)
            .memories(1)
            .build();
        let mut store = Store::new(&self.engine, SandboxState { limits: store_limits });
        store.limiter(|state| &mut state.limits);
        store
            .set_fuel(self.limits.max_fuel)
            .map_err(|e| UnifyError::TransientIo(format!("failed to set wasm fuel: {e}")))?;

        let linker: Linker<SandboxState> = Linker::new(&self.engine);
        let instance = linker
            .instantiate_and_start(&mut store, &module)
            .map_err(|e| UnifyError::Quota(format!("wasm instantiation blocked: {e}")))?;

        let func: TypedFunc<(i32, i32), i32> = instance
            .get_typed_func(&store, export_name)
            .map_err(|e| UnifyError::NotFound(format!("wasm export '{export_name}' missing: {e}")))?;

        let value = func
            .call(&mut store, (a, b))
            .map_err(|e| UnifyError::Quota(format!("wasm execution trapped: {e}")))?;

        let remaining = store.get_fuel().unwrap_or(0);
        let consumed = self.limits.max_fuel.saturating_sub(remaining);
        Ok((value, consumed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Minimal valid WASM module: `(module (func (export "add") (param i32 i32) (result i32) local.get 0 local.get 1 i32.add))`
    const ADD_WASM: &[u8] = &[
        0x00, 0x61, 0x73, 0x6d, // magic
        0x01, 0x00, 0x00, 0x00, // version 1
        // type section: (i32, i32) -> i32
        0x01, 0x07, 0x01, 0x60, 0x02, 0x7f, 0x7f, 0x01, 0x7f,
        // func section: 1 func of type 0
        0x03, 0x02, 0x01, 0x00,
        // export section: "add" -> func 0
        0x07, 0x07, 0x01, 0x03, b'a', b'd', b'd', 0x00, 0x00,
        // code section: local.get 0, local.get 1, i32.add, end
        0x0a, 0x09, 0x01, 0x07, 0x00, 0x20, 0x00, 0x20, 0x01, 0x6a, 0x0b,
    ];

    /// Minimal valid WASM infinite loop: `(module (func (export "spin") (param i32 i32) (result i32) (loop br 0) (i32.const 0)))`
    const LOOP_WASM: &[u8] = &[
        0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00,
        0x01, 0x07, 0x01, 0x60, 0x02, 0x7f, 0x7f, 0x01, 0x7f,
        0x03, 0x02, 0x01, 0x00,
        0x07, 0x08, 0x01, 0x04, b's', b'p', b'i', b'n', 0x00, 0x00,
        0x0a, 0x0b, 0x01, 0x09, 0x00, 0x03, 0x40, 0x0c, 0x00, 0x0b, 0x41, 0x00, 0x0b,
    ];

    /// Minimal valid WASM requesting 32 pages (2 MiB) memory — exceeds 1 MiB cap.
    const BIG_MEM_WASM: &[u8] = &[
        0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00,
        0x01, 0x07, 0x01, 0x60, 0x02, 0x7f, 0x7f, 0x01, 0x7f,
        0x03, 0x02, 0x01, 0x00,
        0x05, 0x03, 0x01, 0x00, 0x20, // memory min = 32 pages (2 MiB)
        0x07, 0x07, 0x01, 0x03, b'a', b'd', b'd', 0x00, 0x00,
        0x0a, 0x09, 0x01, 0x07, 0x00, 0x20, 0x00, 0x20, 0x01, 0x6a, 0x0b,
    ];

    #[test]
    fn executes_valid_wasm_plugin_and_meters_fuel() {
        let rt = WasmPluginRuntime::new(WasmLimits::default());
        let (sum, fuel) = rt.call_i32_binary(ADD_WASM, "add", 19, 23).expect("wasm add");
        assert_eq!(sum, 42);
        assert!(fuel > 0 && fuel < 1000);
    }

    #[test]
    fn infinite_loop_traps_on_fuel_exhaustion() {
        let rt = WasmPluginRuntime::new(WasmLimits { max_fuel: 2_000, max_memory_bytes: 1024 * 1024 });
        let err = rt.call_i32_binary(LOOP_WASM, "spin", 0, 0).expect_err("must trap");
        assert!(matches!(err, UnifyError::Quota(_)));
    }

    #[test]
    fn oversized_memory_request_is_blocked() {
        let rt = WasmPluginRuntime::new(WasmLimits { max_fuel: 10_000, max_memory_bytes: 1024 * 1024 });
        let err = rt.call_i32_binary(BIG_MEM_WASM, "add", 1, 2).expect_err("must block OOM");
        assert!(matches!(err, UnifyError::Quota(_)));
    }
}
