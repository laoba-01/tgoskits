//! `/dev/kvm` — Linux KVM ABI on StarryOS (challenge step 1).
//!
//! The userspace program is unchanged from the nested-virt probe
//! (`kvm-hello.c`): open `/dev/kvm`, create a VM, map one page, create a
//! vcpu, run 5 bytes of real-mode code (`mov al,'K'; out 0x10,al; hlt`),
//! print the char that comes back on `KVM_EXIT_IO`.
//!
//! Step 1 backs `KVM_RUN` with a tiny real-mode interpreter covering exactly
//! that guest. The SVM/axvm path replaces the interpreter next; the ABI and
//! the userspace program stay put.

pub(crate) mod uapi;
mod vcpu;
mod vm;

use alloc::sync::Arc;

use axfs_ng_vfs::{NodeFlags, VfsError, VfsResult};
use axpoll::{IoEvents, Pollable};

use crate::device::DeviceDriver;
use crate::task::UserTaskRef;

use uapi::KVM_API_VERSION;

/// `/dev/kvm` (char major 10, minor 232 — same as Linux kvm).
pub(crate) const KVM_DEVICE_ID: axfs_ng_vfs::DeviceId = axfs_ng_vfs::DeviceId::new(10, 232);

/// System-level KVM control node. VMs are created via `KVM_CREATE_VM`, which
/// returns a new fd (`vm::KvmVm`); vcpus likewise (`vcpu::KvmVcpu`).
pub(crate) struct Kvm;

impl DeviceDriver for Kvm {
    fn read_at(&self, _buf: &mut [u8], _offset: u64) -> VfsResult<usize> {
        Ok(0)
    }

    fn write_at(&self, _buf: &[u8], _offset: u64) -> VfsResult<usize> {
        Err(VfsError::InvalidInput)
    }

    fn ioctl(&self, _current: &UserTaskRef, cmd: u32, arg: usize) -> VfsResult<usize> {
        match cmd {
            uapi::KVM_GET_API_VERSION => Ok(KVM_API_VERSION),
            uapi::KVM_GET_VCPU_MMAP_SIZE => Ok(uapi::KVM_RUN_MMAP_SIZE),
            uapi::KVM_CREATE_VM => {
                // Step 1: machine type 0 only (the default real-mode guest).
                if arg != 0 {
                    return Err(VfsError::InvalidInput);
                }
                let vm = Arc::new(vm::KvmVm::new());
                let fd = crate::file::add_file_like(vm, true).map_err(|_| VfsError::Io)?;
                Ok(fd as usize)
            }
            // Linux returns ENOTTY for unknown kvm system ioctls.
            _ => Err(VfsError::NotATty),
        }
    }

    fn as_pollable(&self) -> Option<&dyn Pollable> {
        Some(self)
    }

    fn flags(&self) -> NodeFlags {
        NodeFlags::NON_CACHEABLE | NodeFlags::STREAM
    }
}

impl Pollable for Kvm {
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

/// Shared copy helpers for KVM ioctl argument structs.
pub(crate) fn copy_in<T: bytemuck::AnyBitPattern>(
    current: &UserTaskRef,
    uaddr: usize,
) -> VfsResult<T> {
    crate::mm::UserConstPtr::<T>::from(uaddr)
        .read(current)
        .map_err(|_| VfsError::InvalidData)
}

pub(crate) fn copy_out<T: bytemuck::NoUninit + Copy>(
    current: &UserTaskRef,
    src: &T,
    uaddr: usize,
) -> VfsResult<()> {
    crate::mm::UserPtr::<T>::from(uaddr)
        .write(current, *src)
        .map_err(|_| VfsError::InvalidData)
}
