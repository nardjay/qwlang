// QW kernel template.
//
// This file is the freestanding entry point. It is normally produced by:
//
//     qw emit --os my_kernel.qw --strict > src/main.rs
//
// The content below is a minimal kernel example. Its build and boot have not
// yet been verified. Replace it with your own `qw emit --os` output.

#![no_std]
#![no_main]

use core::fmt::{self, Write};

#[used]
#[link_section = ".limine_requests_start"]
static LIMINE_REQUESTS_START: [u64; 4] = [
    0xf6b8f4b39de7d1ae,
    0xfab91a6940fcb9cf,
    0x785c6ed015d3e316,
    0x181e920a7852b9d9,
];

#[used]
#[link_section = ".limine_requests"]
static LIMINE_BASE_REVISION: [u64; 3] = [
    0xf9562b2d5c95a6c8,
    0x6a7b384944536bdc,
    3,
];

#[used]
#[link_section = ".limine_requests_end"]
static LIMINE_REQUESTS_END: [u64; 2] = [
    0xadc0e0531bb10d03,
    0x9572709f31764c62,
];

/// Formats into a fixed stack buffer (no heap, no allocator required).
struct StackBuf<'a> {
    buf: &'a mut [u8],
    pos: usize,
}

impl<'a> Write for StackBuf<'a> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let bytes = s.as_bytes();
        let avail = self.buf.len().saturating_sub(self.pos);
        let mut n = avail.min(bytes.len());
        while !s.is_char_boundary(n) {
            n -= 1;
        }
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
    let s = core::str::from_utf8(&buf[..pos])
        .expect("kernel formatting buffer must contain valid UTF-8");
    let mut uart = Uart::new();
    uart.init();
    let _ = write!(uart, "{}", s);
}

#[panic_handler]
fn qw_panic(info: &core::panic::PanicInfo) -> ! {
    let mut uart = Uart::new();
    uart.init();
    let _ = write!(uart, "KERNEL PANIC: {}\r\n", info);
    loop {
        unsafe {
            core::arch::asm!("cli", "hlt", options(nomem, nostack));
        }
    }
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
        let value: u8;
        unsafe {
            core::arch::asm!(
                "in al, dx",
                in("dx") self.base + offset,
                out("al") value,
                options(nomem, nostack, preserves_flags)
            );
        }
        value
    }

    #[inline]
    fn write_reg(&self, offset: u16, value: u8) {
        unsafe {
            core::arch::asm!(
                "out dx, al",
                in("dx") self.base + offset,
                in("al") value,
                options(nomem, nostack, preserves_flags)
            );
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
    loop {
        unsafe {
            core::arch::asm!("cli", "hlt", options(nomem, nostack));
        }
    }
}
