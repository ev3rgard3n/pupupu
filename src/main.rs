use gpio::{GpioOut, sysfs::SysFsGpioOutput};
use rand::{RngExt, rng};
use std::{thread::sleep, time::Duration};

fn init_gpio(pin_n: u16) -> SysFsGpioOutput {
    SysFsGpioOutput::open(pin_n).expect("Не удалось открыть GPIO")
}

fn gpio_loop(pins: &mut [SysFsGpioOutput; 8]) {
    loop {
        let byte = gen_data();

        for (bit_n, pin) in pins.iter_mut().enumerate() {
            let mask = 1u8 << bit_n;
            let value = (byte & mask) != 0;
            write_to_gpio(pin, value);
        }

        sleep(Duration::from_secs(1));
    }
}
fn write_to_gpio(gpio_: &mut SysFsGpioOutput, value: bool) {
    gpio_.set_value(value).expect("blablabla");
}

fn gen_data() -> u8 {
    let mut rng = rng();
    return rng.random_range(0..=255);
}
fn main() {
    let gpio0 = init_gpio(0);
    let gpio1 = init_gpio(1);
    let gpio2 = init_gpio(2);
    let gpio3 = init_gpio(3);
    let gpio4 = init_gpio(4);
    let gpio5 = init_gpio(5);
    let gpio6 = init_gpio(6);
    let gpio7 = init_gpio(7);
    let mut pins = [gpio0, gpio1, gpio2, gpio3, gpio4, gpio5, gpio6, gpio7];
    gpio_loop(&mut pins);
}
