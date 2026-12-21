//! Linux KVM userspace ABI subset used by `/dev/kvm` (step 1).
//!
//! Only the ioctls and structs that `kvm-hello.c` needs. Numbers and layouts
//! match `linux/kvm.h` so the same guest program runs against Linux's KVM and
//! against StarryOS.

use bytemuck::{AnyBitPattern, NoUninit};

// ---- ioctl numbers (asm-generic _IO/_IOR/_IOW/_IOWR) ----

pub const KVM_GET_API_VERSION: u32 = 0xAE00;
pub const KVM_CREATE_VM: u32 = 0xAE01;
pub const KVM_GET_VCPU_MMAP_SIZE: u32 = 0xAE04;

pub const KVM_RUN: u32 = 0xAE80;

// VM-fd ioctls
pub const KVM_SET_USER_MEMORY_REGION: u32 = 0x4020_AE46;
pub const KVM_CREATE_VCPU: u32 = 0xAE41;

// VCPU-fd ioctls
pub const KVM_GET_REGS: u32 = 0x8090_AE81;
pub const KVM_SET_REGS: u32 = 0x4090_AE82;
pub const KVM_GET_SREGS: u32 = 0x8138_AE83;
pub const KVM_SET_SREGS: u32 = 0x4138_AE84;

/// `KVM_API_VERSION` as returned by `KVM_GET_API_VERSION`.
pub const KVM_API_VERSION: usize = 12;

// ---- structs ----

/// `struct kvm_userspace_memory_region` (32 bytes).
#[repr(C)]
#[derive(Clone, Copy, Default, AnyBitPattern, NoUninit)]
pub struct KvmUserspaceMemoryRegion {
    pub slot: u32,
    pub flags: u32,
    pub guest_phys_addr: u64,
    pub memory_size: u64,
    pub userspace_addr: u64,
}

/// `struct kvm_segment` (partial fields we touch; 16 bytes like Linux).
#[repr(C)]
#[derive(Clone, Copy, Default, AnyBitPattern, NoUninit)]
pub struct KvmSegment {
    pub base: u64,
    pub limit: u32,
    pub selector: u16,
    pub type_: u8,
    pub present: u8,
    pub dpl: u8,
    pub db: u8,
    pub s: u8,
    pub l: u8,
    pub g: u8,
    pub avl: u8,
    pub unusable: u8,
    pub padding: u8,
}

/// `struct kvm_dtable` (16 bytes).
#[repr(C)]
#[derive(Clone, Copy, Default, AnyBitPattern, NoUninit)]
pub struct KvmDtable {
    pub base: u64,
    pub limit: u16,
    pub padding: [u16; 3],
}

/// `struct kvm_sregs` (312 bytes in Linux).
#[repr(C)]
#[derive(Clone, Copy, Default, AnyBitPattern, NoUninit)]
pub struct KvmSregs {
    pub cs: KvmSegment,
    pub ds: KvmSegment,
    pub es: KvmSegment,
    pub fs: KvmSegment,
    pub gs: KvmSegment,
    pub ss: KvmSegment,
    pub tr: KvmSegment,
    pub ldt: KvmSegment,
    pub gdt: KvmDtable,
    pub idt: KvmDtable,
    pub cr0: u64,
    pub cr2: u64,
    pub cr3: u64,
    pub cr4: u64,
    pub cr8: u64,
    pub efer: u64,
    pub apic_base: u64,
    pub interrupt_bitmap: [u64; 4],
}

/// `struct kvm_regs` (144 bytes in Linux).
#[repr(C)]
#[derive(Clone, Copy, Default, AnyBitPattern, NoUninit)]
pub struct KvmRegs {
    pub rax: u64,
    pub rbx: u64,
    pub rcx: u64,
    pub rdx: u64,
    pub rsi: u64,
    pub rdi: u64,
    pub rsp: u64,
    pub rbp: u64,
    pub r8: u64,
    pub r9: u64,
    pub r10: u64,
    pub r11: u64,
    pub r12: u64,
    pub r13: u64,
    pub r14: u64,
    pub r15: u64,
    pub rip: u64,
    pub rflags: u64,
}

/// `struct kvm_run` exit reasons we emit.
pub const KVM_EXIT_IO: u32 = 2;
pub const KVM_EXIT_HLT: u32 = 5;
pub const KVM_EXIT_IO_OUT: u32 = 1;

/// `KVM_GET_VCPU_MMAP_SIZE` result: one page holds `struct kvm_run`.
pub const KVM_RUN_MMAP_SIZE: usize = 0x1000;

/// Prefix of `struct kvm_run` sufficient for IO/HLT exits (one page).
///
/// Linux layout (verified against v6.12 `include/uapi/linux/kvm.h`):
/// `exit_reason` at 8, `cr8` at 16, `apic_base` at 24, `io` union member at
/// 32 (`direction`/`size`/`port`/`count`/`data_offset`).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct KvmRun {
    pub request_interrupt_window: u8,
    pub immediate_exit: u8,
    pub padding1: [u8; 6],
    pub exit_reason: u32,
    pub ready_for_interrupt_injection: u8,
    pub if_flag: u8,
    pub flags: u16,
    pub cr8: u64,
    pub apic_base: u64,
    // union { ... struct { u8 direction; u8 size; u16 port; u32 count; u64 data_offset; } io; ... }
    pub io_direction: u8,
    pub io_size: u8,
    pub io_port: u16,
    pub io_count: u32,
    pub io_data_offset: u64,
    // IO data follows at `io_data_offset` (Linux: 256); rest of the page pads
    // to KVM_GET_VCPU_MMAP_SIZE.
    pub _pad: [u8; KVM_RUN_MMAP_SIZE - 48],
}

impl Default for KvmRun {
    fn default() -> Self {
        // SAFETY: KvmRun is a POD of fixed size and all-zero is a valid state
        // (exit_reason 0 = KVM_EXIT_UNKNOWN, unused by step 1).
        unsafe { core::mem::zeroed() }
    }
}

/// Linux places IO payload at offset 256 in `struct kvm_run`.
pub const KVM_RUN_IO_DATA_OFFSET: u64 = 256;

const _: () = assert!(core::mem::size_of::<KvmRun>() == KVM_RUN_MMAP_SIZE);
const _: () = assert!(core::mem::size_of::<KvmRegs>() == 144);
const _: () = assert!(core::mem::size_of::<KvmSregs>() == 312);
