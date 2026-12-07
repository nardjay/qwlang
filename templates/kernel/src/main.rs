// QW kernel template.
//
// This file is the freestanding entry point. It is normally produced by:
//
//     qw emit --os my_kernel.qw --strict > src/main.rs
//
// The content below is a minimal working kernel so the template builds out of
// the box. Replace it with your own `qw emit --os` output.

#![no_std]
#![no_main]

use core::fmt::{self, Write};

/// Formats into a fixed stack buffer (no heap, no allocator required).
struct StackBuf<'a> {
    buf: &'a mut [u8],
    pos: usize,
}

impl<'a> Write for StackBuf<'a> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let bytes = s.as_bytes();
        let avail = self.buf.len().saturating_sub(self.pos);
        let n = avail.min(bytes.len());
        self.buf[self.pos..self.pos + n].copy_from_slice(&bytes[..n]);
        self.pos += n;
        Ok(())
    }
}

pub fn qw_kernel_fmt(args: fmt::Arguments) {
    let mut buf = [0u8; 1024];
    let pos = {
        let mut w = StackBuf { buf: &mut buf, pos: 0 };
        let _ = fmt::write(&mut w, args);
        w.pos
    };
    let s = core::str::from_utf8(&buf[..pos]).unwrap_or("");
    let mut uart = Uart::new();
    uart.init();
    let _ = write!(uart, "{}", s);
}

#[panic_handler]
fn qw_panic(info: &core::panic::PanicInfo) -> ! {
    let mut uart = Uart::new();
    uart.init();
    let _ = write!(uart, "KERNEL PANIC: {}\r\n", info);
    loop {}
}

/// Minimal x86_64 serial port (COM1, 0x3F8) driver.
pub struct Uart {
    base: u16,
}

impl Uart {
    pub const fn new() -> Self {
        Uart { base: 0x3F8 }
    }

    #[inline]
    fn read_reg(&self, offset: u16) -> u8 {
        unsafe { core::ptr::read_volatile((self.base as usize + offset as usize) as *const u8) }
    }

    #[inline]
    fn write_reg(&self, offset: u16, value: u8) {
        unsafe {
            core::ptr::write_volatile((self.base as usize + offset as usize) as *mut u8, value)
        }
    }

    pub fn init(&mut self) {
        self.write_reg(1, 0x00); // disable interrupts
        self.write_reg(3, 0x80); // enable DLAB
        self.write_reg(0, 0x03); // divisor low
        self.write_reg(1, 0x00); // divisor high
        self.write_reg(3, 0x03); // 8N1
        self.write_reg(2, 0xC7); // enable FIFO
        self.write_reg(4, 0x0B); // RTS/DSR set
    }

    pub fn write_byte(&mut self, byte: u8) {
        while self.read_reg(5) & 0x20 == 0 {}
        self.write_reg(0, byte);
    }
}

impl Write for Uart {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for b in s.bytes() {
            self.write_byte(b);
        }
        Ok(())
    }
}

pub fn qw_kernel_print(s: &str) {
    let mut uart = Uart::new();
    uart.init();
    let _ = write!(uart, "{}", s);
}

#[no_mangle]
pub extern "C" fn _start() -> ! {
    let mut qw_uart = Uart::new();
    qw_uart.init();
    qw_kernel_print("QW kernel booted\n");
    qw_kernel_fmt(format_args!("serial ready at 0x{:X}\n", 0x3F8));
    loop { core::hint::spin_loop(); }
}
