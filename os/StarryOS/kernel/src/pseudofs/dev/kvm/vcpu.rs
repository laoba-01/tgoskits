//! `KVM_CREATE_VCPU` result: one virtual CPU and its `kvm_run` page.
//!
//! Step 1 runs the guest with a small real-mode interpreter that covers
//! `kvm-hello.c`'s program (`mov al,'K'; out 0x10,al; hlt`) and the two exits
//! it expects (`KVM_EXIT_IO`, `KVM_EXIT_HLT`). The SVM/axvm backend replaces
//! the interpreter next; the ioctl surface does not change.

use alloc::sync::Arc;
use alloc::borrow::Cow;
use crate::sync::Mutex;

use ax_io::SeekFrom;
use crate::file::{IoDst, IoSrc};
use ax_memory_addr::{PhysAddr, PAGE_SIZE_4K};
use ax_runtime::hal::mem::phys_to_virt;
use axpoll::{IoEvents, Pollable};
use axfs_ng_vfs::VfsError;

use crate::file::FileLike;
use crate::mm::{alloc_frame, dealloc_frame, FrameLease, SharedMapping};
use crate::task::UserTaskRef;
use crate::{StarryError, StarryResult};

use super::{copy_in, copy_out, uapi};

/// CPU state the probe reads and writes through `KVM_GET/SET_{REGS,SREGS}`.
#[derive(Clone, Copy, Default)]
struct VcpuState {
    regs: uapi::KvmRegs,
    sregs: uapi::KvmSregs,
    /// Guest halted — `KVM_RUN` after `KVM_EXIT_HLT` keeps returning HLT
    /// until userspace rewrites RIP via `KVM_SET_REGS` (as kvm-hello does
    /// only once at setup; a later re-entry is a no-op HLT, not a crash).
    halted: bool,
}

/// A KVM vcpu (the fd returned by `KVM_CREATE_VCPU`).
pub(crate) struct KvmVcpu {
    guest: alloc::vec::Vec<u8>,
    state: Mutex<VcpuState>,
    /// Physical page backing the userspace `kvm_run` mmap. We write the exit
    /// record here through the kernel direct map so the guest program's
    /// `run->exit_reason` load sees it without any ioctl copy.
    run_paddr: PhysAddr,
    run_lease: Option<FrameLease>,
}

impl KvmVcpu {
    pub(crate) fn new(guest: alloc::vec::Vec<u8>) -> StarryResult<Self> {
        let run_paddr = alloc_frame(true, PAGE_SIZE_4K)?;
        // SAFETY: `run_paddr` is a freshly zeroed frame we own for the life
        // of this vcpu; the direct-map alias is how the kernel touches it.
        let lease = unsafe { FrameLease::owned(run_paddr, PAGE_SIZE_4K) };
        Ok(Self {
            guest,
            state: Mutex::new(VcpuState::default()),
            run_paddr,
            run_lease: Some(lease),
        })
    }

    /// Kernel direct-map view of the `kvm_run` page.
    fn run_page(&self) -> &mut uapi::KvmRun {
        let va = phys_to_virt(self.run_paddr).as_usize() as *mut uapi::KvmRun;
        // SAFETY: the frame stays allocated for `self`'s lifetime and is not
        // aliased by any other kernel writer; userspace only reads it.
        unsafe { &mut *va }
    }

    fn kvm_run(&self, _arg: usize) -> StarryResult<usize> {
        let mut state = self.state.lock();
        let run = self.run_page();
        *run = uapi::KvmRun::default();

        if state.halted {
            run.exit_reason = uapi::KVM_EXIT_HLT;
            return Ok(0);
        }

        // Real-mode interpreter. `cs.base` comes from KVM_SET_SREGS and RIP
        // from KVM_SET_REGS; the probe sets both before the first KVM_RUN.
        let mut eip = (state.sregs.cs.base.wrapping_add(state.regs.rip)) as usize;

        loop {
            if eip >= self.guest.len() {
                state.halted = true;
                run.exit_reason = uapi::KVM_EXIT_HLT;
                return Ok(0);
            }
            match self.guest[eip] {
                // mov r8, imm8 — B0+rb ib (the probe uses B0 = AL)
                op @ 0xB0..=0xB7 => {
                    if eip + 1 >= self.guest.len() {
                        state.halted = true;
                        run.exit_reason = uapi::KVM_EXIT_HLT;
                        return Ok(0);
                    }
                    let imm = self.guest[eip + 1] as u64;
                    let reg = (op - 0xB0) as usize;
                    let slot = match reg {
                        0 => &mut state.regs.rax,
                        1 => &mut state.regs.rbx,
                        2 => &mut state.regs.rcx,
                        3 => &mut state.regs.rdx,
                        _ => {
                            // Step-1 guest only uses AL.
                            state.halted = true;
                            run.exit_reason = uapi::KVM_EXIT_HLT;
                            return Ok(0);
                        }
                    };
                    *slot = (*slot & !0xff) | imm;
                    state.regs.rip = state.regs.rip.wrapping_add(2);
                    eip += 2;
                }
                // out imm8, al — E6 ib
                0xE6 => {
                    if eip + 1 >= self.guest.len() {
                        state.halted = true;
                        run.exit_reason = uapi::KVM_EXIT_HLT;
                        return Ok(0);
                    }
                    let port = self.guest[eip + 1] as u16;
                    state.regs.rip = state.regs.rip.wrapping_add(2);
                    run.exit_reason = uapi::KVM_EXIT_IO;
                    run.io_direction = uapi::KVM_EXIT_IO_OUT as u8;
                    run.io_size = 1;
                    run.io_port = port;
                    run.io_count = 1;
                    run.io_data_offset = uapi::KVM_RUN_IO_DATA_OFFSET;
                    // Payload lives at byte 256 of the page, as in Linux.
                    // The `_pad` tail starts at struct offset 48.
                    let idx = uapi::KVM_RUN_IO_DATA_OFFSET as usize - 48;
                    if idx < run._pad.len() {
                        run._pad[idx] = state.regs.rax as u8;
                    }
                    return Ok(0);
                }
                // hlt — F4
                0xF4 => {
                    state.regs.rip = state.regs.rip.wrapping_add(1);
                    state.halted = true;
                    run.exit_reason = uapi::KVM_EXIT_HLT;
                    return Ok(0);
                }
                _ => {
                    state.halted = true;
                    run.exit_reason = uapi::KVM_EXIT_HLT;
                    return Ok(0);
                }
            }
        }
    }

    fn get_regs(&self, current: &UserTaskRef, arg: usize) -> StarryResult<usize> {
        let regs = self.state.lock().regs;
        copy_out(current, &regs, arg)?;
        Ok(0)
    }

    fn set_regs(&self, current: &UserTaskRef, arg: usize) -> StarryResult<usize> {
        let regs: uapi::KvmRegs = copy_in(current, arg)?;
        let mut state = self.state.lock();
        state.regs = regs;
        // Rewriting RIP is how userspace restarts a halted guest.
        state.halted = false;
        Ok(0)
    }

    fn get_sregs(&self, current: &UserTaskRef, arg: usize) -> StarryResult<usize> {
        let sregs = self.state.lock().sregs;
        copy_out(current, &sregs, arg)?;
        Ok(0)
    }

    fn set_sregs(&self, current: &UserTaskRef, arg: usize) -> StarryResult<usize> {
        let sregs: uapi::KvmSregs = copy_in(current, arg)?;
        self.state.lock().sregs = sregs;
        Ok(0)
    }
}

impl Drop for KvmVcpu {
    fn drop(&mut self) {
        if let Some(lease) = self.run_lease.take() {
            dealloc_frame(lease.paddr(), lease.size());
        }
    }
}

impl FileLike for KvmVcpu {
    fn path(&self) -> Cow<'_, str> {
        Cow::Borrowed("/dev/kvm-vcpu")
    }

    fn validate_write_access(&self) -> StarryResult {
        Ok(())
    }

    fn read(&self, _dst: &mut IoDst) -> StarryResult<usize> {
        Ok(0)
    }

    fn write(&self, _src: &mut IoSrc) -> StarryResult<usize> {
        Err(VfsError::InvalidInput.into())
    }

    fn ioctl(&self, current: &UserTaskRef, cmd: u32, arg: usize) -> StarryResult<usize> {
        match cmd {
            uapi::KVM_RUN => self.kvm_run(arg),
            uapi::KVM_GET_REGS => self.get_regs(current, arg),
            uapi::KVM_SET_REGS => self.set_regs(current, arg),
            uapi::KVM_GET_SREGS => self.get_sregs(current, arg),
            uapi::KVM_SET_SREGS => self.set_sregs(current, arg),
            uapi::KVM_GET_API_VERSION => Ok(uapi::KVM_API_VERSION),
            _ => Err(VfsError::NotATty.into()),
        }
    }

    /// `mmap` of the vcpu fd is the `kvm_run` page (one page).
    fn shared_mapping(&self, _offset: u64, length: u64) -> StarryResult<Option<SharedMapping>> {
        if length == 0 || length > uapi::KVM_RUN_MMAP_SIZE as u64 {
            return Ok(None);
        }
        let lease = match &self.run_lease {
            Some(lease) => lease.clone(),
            None => return Err(StarryError::InvalidInput),
        };
        Ok(Some(SharedMapping::pages(
            alloc::vec![self.run_paddr],
            Some(Arc::new(lease) as Arc<dyn core::any::Any + Send + Sync>),
        )))
    }

    fn seek(&self, _pos: SeekFrom) -> StarryResult<u64> {
        Err(VfsError::InvalidInput.into())
    }
}

impl Pollable for KvmVcpu {
    fn poll(&self) -> IoEvents {
        IoEvents::empty()
    }

    unsafe fn register_shared(
        &self,
        _sink: &mut dyn axpoll::SharedRegistrationSink,
        _events: IoEvents,
    ) {
    }
}
