//! The chip has no atomic instructions, so LLVM calls these. With one core, an
//! aligned load or store is a single instruction and already atomic.

macro_rules! atomics {
    ($load:ident, $store:ident, $kind:ty) => {
        #[unsafe(no_mangle)]
        unsafe extern "C" fn $load(pointer: *const $kind, _order: i32) -> $kind {
            // SAFETY: the compiler passes a valid, aligned atomic.
            unsafe { pointer.read_volatile() }
        }

        #[unsafe(no_mangle)]
        unsafe extern "C" fn $store(pointer: *mut $kind, value: $kind, _order: i32) {
            // SAFETY: the compiler passes a valid, aligned atomic.
            unsafe { pointer.write_volatile(value) }
        }
    };
}

atomics!(__atomic_load_1, __atomic_store_1, u8);
atomics!(__atomic_load_2, __atomic_store_2, u16);
atomics!(__atomic_load_4, __atomic_store_4, u32);
