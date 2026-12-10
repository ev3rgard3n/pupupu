#![allow(missing_docs)]

use kernel::{
    bindings,
    device::Core,
    dma::{Coherent, Device, DmaMask},
    io::{io_project, mem::IoMem, Io},
    of, platform,
    prelude::*,
};

const PINS: u32 = 0xff << 16;
const CHANNEL: usize = 0x500;
const ENABLE: usize = 0xff0;

struct GpioDriver;

struct Region {
    start: u64,
    size: u64,
}

impl Drop for Region {
    fn drop(&mut self) {
        unsafe { bindings::release_mem_region(self.start, self.size) };
    }
}

fn reserve(pdev: &platform::Device<Core<'_>>, index: u32) -> Result<Region> {
    let resource = pdev.resource_by_index(index).ok_or(ENODEV)?;
    let start = resource.start();
    let size = resource.size();
    let region = unsafe { bindings::request_mem_region(start, size, c"gpio_dma".as_ptr()) };
    if region.is_null() {
        return Err(EBUSY);
    }
    Ok(Region { start, size })
}

struct Board<'a> {
    gpio: IoMem<'a, 0x1000>,
    dma: IoMem<'a, 0x1000>,
    memory: Option<Coherent<[u32; 18]>>,
    fsel1: u32,
    fsel2: u32,
    levels: u32,
    enabled: u32,
    _gpio_region: Region,
    _dma_region: Region,
}

fn set_output_mode(value: u32, pin: u32) -> u32 {
    let shift = (pin % 10) * 3;
    (value & !(7 << shift)) | (1 << shift)
}

fn byte_masks(byte: u8) -> (u32, u32) {
    (u32::from(byte) << 16, u32::from(!byte) << 16)
}

impl Board<'_> {
    fn setup(&self) {
        self.gpio.write32(PINS, 0x28);
        let mut a = self.fsel1;
        let mut b = self.fsel2;
        for pin in 16..=19 {
            a = set_output_mode(a, pin);
        }
        for pin in 20..=23 {
            b = set_output_mode(b, pin);
        }
        self.gpio.write32(a, 0x04);
        self.gpio.write32(b, 0x08);
        self.dma.write32(self.enabled | (1 << 5), ENABLE);
    }

    fn read_byte(&self) -> u8 {
        ((self.gpio.read32(0x34) >> 16) & 0xff) as u8
    }

    fn write_cpu(&self, byte: u8) {
        let (set, clear) = byte_masks(byte);
        self.gpio.write32(clear, 0x28);
        self.gpio.write32(set, 0x1c);
    }

    fn reset_dma(&self) -> Result {
        self.dma.write32(1 << 31, CHANNEL);
        for _ in 0..1_000_000 {
            if self.dma.read32(CHANNEL) & ((1 << 31) | 1) == 0 {
                return Ok(());
            }
            core::hint::spin_loop();
        }
        Err(ETIMEDOUT)
    }

    fn write_dma(&self, byte: u8) -> Result {
        self.reset_dma()?;
        let memory = self.memory.as_ref().ok_or(EINVAL)?;
        let address = u32::try_from(memory.dma_address()).map_err(|_| EINVAL)?;
        if address & 31 != 0 {
            return Err(EINVAL);
        }
        let (set, clear) = byte_masks(byte);
        let words = [
            8, address + 64, 0x7e200028, 4, 0, address + 32, 0, 0,
            8, address + 68, 0x7e20001c, 4, 0, 0, 0, 0,
            clear, set,
        ];
        for (index, word) in words.into_iter().enumerate() {
            io_project!(memory, [panic: index]).copy_write(word);
        }
        self.dma.write32(7, CHANNEL + 0x20);
        self.dma.write32(address, CHANNEL + 0x04);
        self.dma.write32((1 << 28) | 1, CHANNEL);
        for _ in 0..1_000_000 {
            let status = self.dma.read32(CHANNEL);
            if status & (1 << 8) != 0 {
                return Err(EIO);
            }
            if status & 1 == 0 && status & 2 != 0 {
                return Ok(());
            }
            core::hint::spin_loop();
        }
        Err(ETIMEDOUT)
    }
}

impl Drop for Board<'_> {
    fn drop(&mut self) {
        if self.reset_dma().is_err() {
            if let Some(memory) = self.memory.take() {
                core::mem::forget(memory);
            }
            pr_err!("DMA did not stop; buffer kept allocated\n");
            return;
        }
        let enabled = self.dma.read32(ENABLE);
        self.dma.write32((enabled & !(1 << 5)) | (self.enabled & (1 << 5)), ENABLE);
        self.gpio.write32(PINS & !self.levels, 0x28);
        self.gpio.write32(PINS & self.levels, 0x1c);
        let a = self.gpio.read32(0x04);
        let b = self.gpio.read32(0x08);
        self.gpio.write32((a & !(0xfff << 18)) | (self.fsel1 & (0xfff << 18)), 0x04);
        self.gpio.write32((b & !0xfff) | (self.fsel2 & 0xfff), 0x08);
    }
}

kernel::of_device_table!(
    OF_TABLE,
    <GpioDriver as platform::Driver>::IdInfo,
    [(of::DeviceId::new(c"pupupu,gpio-dma-test"), ())]
);

impl platform::Driver for GpioDriver {
    type IdInfo = ();
    type Data<'bound> = Self;
    const OF_ID_TABLE: Option<of::IdTable<Self::IdInfo>> = Some(&OF_TABLE);

    fn probe<'bound>(
        pdev: &'bound platform::Device<Core<'_>>,
        _info: Option<&'bound Self::IdInfo>,
    ) -> impl PinInit<Self, Error> + 'bound {
        let gpio_region = reserve(pdev, 0)?;
        let dma_region = reserve(pdev, 1)?;
        let gpio = pdev.io_request_by_index(0).ok_or(ENODEV)?
            .iomap_sized::<0x1000>()?;
        let dma = pdev.io_request_by_index(1).ok_or(ENODEV)?
            .iomap_sized::<0x1000>()?;
        if dma.read32(CHANNEL) & 1 != 0 {
            return Err(EBUSY);
        }
        unsafe { pdev.dma_set_mask_and_coherent(DmaMask::new::<32>())? };
        let memory = Coherent::<[u32; 18]>::zeroed(pdev.as_ref(), GFP_KERNEL)?;
        let board = Board {
            fsel1: gpio.read32(0x04),
            fsel2: gpio.read32(0x08),
            levels: gpio.read32(0x34),
            enabled: dma.read32(ENABLE),
            gpio,
            dma,
            memory: Some(memory),
            _gpio_region: gpio_region,
            _dma_region: dma_region,
        };
        board.setup();
        if board.gpio.read32(0x04) & (0xfff << 18) != 0x09240000
            || board.gpio.read32(0x08) & 0xfff != 0x249 {
            return Err(EIO);
        }
        for value in 0..=255u16 {
            board.write_cpu(value as u8);
            if board.read_byte() != value as u8 {
                return Err(EIO);
            }
        }
        pr_info!("CPU_OK bytes=256\n");
        for value in 0..=255u16 {
            board.write_dma(value as u8)?;
            if board.read_byte() != value as u8 {
                return Err(EIO);
            }
        }
        pr_info!("DMA_OK bytes=256\n");
        drop(board);
        pr_info!("RPI4_GPIO_DMA_OK\n");
        Ok(Self)
    }
}

kernel::module_platform_driver! {
    type: GpioDriver,
    name: "main",
    authors: ["pupupu"],
    description: "GPIO16-23 CPU and DMA test",
    license: "GPL",
}
