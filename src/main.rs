//! # Pico USB Serial Example
//!
//! Creates a USB Serial device on a Pico board, with the USB driver running in
//! the main thread.
//!
//! This will create a USB Serial device echoing anything it receives. Incoming
//! ASCII characters are converted to upercase, so you can tell it is working
//! and not just local-echo!
//!
//! See the `Cargo.toml` file for Copyright and license details.

#![no_std]
#![no_main]
use core::fmt;
use defmt::*;
use defmt_rtt as _;
use ds18b20::Ds18b20;
use embedded_graphics::{
    mono_font::{
        ascii::{FONT_10X20, FONT_6X10},
        MonoTextStyleBuilder,
    },
    pixelcolor::BinaryColor,
    prelude::Point,
    text::{Baseline, Text},
    Drawable,
};
use embedded_hal::digital::OutputPin;
use panic_probe as _;
// The macro for our start-up function
use rp_pico::{
    entry,
    hal::{
        fugit::{self, ExtU32, RateExtU32},
        gpio::{FunctionI2C, FunctionSioOutput, InOutPin, Pin},
        Clock,
    },
    pac::I2C0,
};

// Ensure we halt the program on panic (if we don't mention this crate it won't
// be linked)

// A shorter alias for the Peripheral Access Crate, which provides low-level
// register access
use rp_pico::hal::pac;

// A shorter alias for the Hardware Abstraction Layer, which provides
// higher-level drivers.
use rp_pico::hal;
use ssd1306::{
    mode::DisplayConfig, prelude::DisplayRotation, size::DisplaySize128x64, I2CDisplayInterface,
    Ssd1306,
};

// USB Device support
use core::fmt::Write as _;
use usb_device::{class_prelude::*, prelude::*};

// USB Communications Class Device support
use usbd_serial::{embedded_io::Write as _, SerialPort};

// Used to demonstrate writing formatted strings
use heapless::String;

/// Entry point to our bare-metal application.
///
/// The `#[entry]` macro ensures the Cortex-M start-up code calls this function
/// as soon as all global variables are initialised.
///
/// The function configures the RP2040 peripherals, then echoes any characters
/// received over USB Serial.
#[entry]
fn main() -> ! {
    // Grab our singleton objects
    let mut pac = pac::Peripherals::take().unwrap();
    let mut core = pac::CorePeripherals::take().unwrap();

    // Set up the watchdog driver - needed by the clock setup code
    let mut watchdog = hal::Watchdog::new(pac.WATCHDOG);

    // Configure the clocks
    //
    // The default is to generate a 125 MHz system clock
    let clocks = hal::clocks::init_clocks_and_plls(
        rp_pico::XOSC_CRYSTAL_FREQ,
        pac.XOSC,
        pac.CLOCKS,
        pac.PLL_SYS,
        pac.PLL_USB,
        &mut pac.RESETS,
        &mut watchdog,
    )
    .ok()
    .unwrap();

    let timer = hal::Timer::new(pac.TIMER, &mut pac.RESETS, &clocks);
    info!("hallo");
    let sio = hal::Sio::new(pac.SIO);
    let pins = rp_pico::Pins::new(
        pac.IO_BANK0,
        pac.PADS_BANK0,
        sio.gpio_bank0,
        &mut pac.RESETS,
    );

    // Set up the USB driver
    let usb_bus = UsbBusAllocator::new(hal::usb::UsbBus::new(
        pac.USBCTRL_REGS,
        pac.USBCTRL_DPRAM,
        clocks.usb_clock,
        true,
        &mut pac.RESETS,
    ));

    // Set up the USB Communications Class Device driver
    let mut serial = SerialPort::new(&usb_bus);

    // Create a USB device with a fake VID and PID
    let mut usb_dev = UsbDeviceBuilder::new(&usb_bus, UsbVidPid(0x16c0, 0x27dd))
        .strings(&[StringDescriptors::default()
            .manufacturer("Fake company")
            .product("Serial port")
            .serial_number("TEST")])
        .unwrap()
        .device_class(2) // from: https://www.usb.org/defined-class-codes
        .build();

    // let address = one_wire_bus::Address(16);

    // serial
    //     .write_fmt(format_args!("constructing sensor \n",))
    //     .unwrap();
    // let mut d18b20 = Ds18b20::new::<()>(address).unwrap();
    let one_wire_pin = InOutPin::new(pins.gpio16.into_function::<FunctionSioOutput>());
    let mut one_wire_bus = one_wire_bus::OneWire::new(one_wire_pin).unwrap();
    // serial
    //     .write_fmt(format_args!("constructing sensor \n",))
    //     .unwrap();

    let mut delay = cortex_m::delay::Delay::new(core.SYST, clocks.system_clock.freq().to_Hz());

    // print_serial!("hi\r");
    // d18b20
    //     .start_temp_measurement(&mut one_wire_bus, &mut delay)
    //     .unwrap();
    // delay.delay_ms(500);
    // let data = d18b20.read_data(&mut one_wire_bus, &mut delay).unwrap();
    // serial
    //     .write_fmt(format_args!("temp: {}\r", data.temperature))
    //     .unwrap();

    let mut relay = pins
        .gpio8
        .into_push_pull_output_in_state(hal::gpio::PinState::Low);

    let mut sensor = None;
    let mut said_hello = false;
    let mut search_state = None;
    let mut temp = 0.;

    watchdog.start(4_000_000u32.micros());
    // let devices = one_wire_bus.devices(false, &mut delay).count();
    let sda_pin: Pin<_, FunctionI2C, _> = pins.gpio6.reconfigure();
    let scl_pin: Pin<_, FunctionI2C, _> = pins.gpio7.reconfigure();

    // Create the I²C drive, using the two pre-configured pins. This will fail
    // at compile time if the pins are in the wrong mode, or if this I²C
    // peripheral isn't available on these pins!
    let i2c = hal::I2C::i2c1(
        pac.I2C1,
        sda_pin,
        scl_pin, // Try `not_an_scl_pin` here
        400u32.kHz(),
        &mut pac.RESETS,
        &clocks.system_clock,
    );
    let interface = I2CDisplayInterface::new(i2c);
    let mut display = Ssd1306::new(interface, DisplaySize128x64, DisplayRotation::Rotate180)
        .into_buffered_graphics_mode();
    display.init().unwrap();

    let text_style = MonoTextStyleBuilder::new()
        .font(&FONT_10X20)
        .text_color(BinaryColor::On)
        .build();

    Text::with_baseline("Hello world!", Point::zero(), text_style, Baseline::Top)
        .draw(&mut display)
        .unwrap();

    Text::with_baseline("Hello Rust!", Point::new(0, 16), text_style, Baseline::Top)
        .draw(&mut display)
        .unwrap();

    // display.clear_buffer();
    display.flush().unwrap();
    // let mut display = display.into_terminal_mode();
    loop {
        // display.clear().unwrap();
        info!("hallo");

        // for c in 65..91 {
        //     let _ = display.write_str(unsafe { core::str::from_utf8_unchecked(&[c]) });
        // }
        // let _ = display.write_str(unsafe { core::str::from_utf8_unchecked("time".as_bytes()) });

        // The `write!()` macro is also supported
        // core::write!(display, "Hello, {}", "g");
        // display.write_fmt(format_args!("Hallo {}", "world"));
        // error!("w");
        watchdog.feed();
        // A welcome message at the beginning
        if !said_hello && timer.get_counter().ticks() >= 2_000_000 {
            said_hello = true;
            let _ = serial.write(b"Hello, World!\r\n");

            let time = timer.get_counter().ticks();
            let mut text: String<64> = String::new();
            writeln!(&mut text, "Current timer ticks: {}", time).unwrap();
            // let _ = display.write_str(unsafe { core::str::from_utf8_unchecked("time".as_bytes()) });

            // This only works reliably because the number of bytes written to
            // the serial port is smaller than the buffers available to the USB
            // peripheral. In general, the return value should be handled, so that
            // bytes not transferred yet don't get lost.
            let _ = serial.write(text.as_bytes());
        }
        if sensor.is_none() {
            if let Some((device_address, _)) = one_wire_bus
                .device_search(search_state, false, &mut delay)
                .unwrap()
            {
                let _ = serial.write(b"found_device!\r\n");
                // search_state = Some(state);
                let mut text: String<64> = String::new();
                writeln!(&mut text, "device_addr: {:?}", device_address).unwrap();
                let _ = serial.write(text.as_bytes());

                if device_address.family_code() != ds18b20::FAMILY_CODE {
                    // skip other devices
                    continue;
                }
                // // You will generally create the sensor once, and save it for later
                sensor = Some(Ds18b20::new::<String<64>>(device_address).unwrap());
                let _ = serial.write(b"found_device!\r\n");
            }
        }

        // serial.write_fmt(format_args!("found 0 devices\r\n"));
        // serial.write_fmt(format_args!("found {:?} devices\r\n", devices));

        if let Some(sensor) = &sensor {
            sensor.start_temp_measurement(&mut one_wire_bus, &mut delay);
            let sensor_data = sensor.read_data(&mut one_wire_bus, &mut delay).unwrap();
            // let mut text: String<64> = String::new();
            temp = sensor_data.temperature;
            display.clear_buffer();

            let mut text: String<64> = String::new();
            writeln!(&mut text, "temp: {:.2?}", temp).unwrap();
            Text::with_baseline(&text, Point::new(0, 32), text_style, Baseline::Middle)
                .draw(&mut display)
                .unwrap();
            display.flush().unwrap();
            // write!(&mut text, "Temp {:.2}°C\r", sensor_data.temperature);
            // let _ = serial.write(text.as_bytes());
        }

        if temp <= 58. {
            relay.set_high();
        } else {
            relay.set_low();
        }
        delay.delay_ms(50);

        // if let Some((device_address, state)) = one_wire_bus
        //     .device_search(search_state.as_ref(), false, &mut delay)
        //     .unwrap()
        // {
        //     // serial.write_fmt(format_args!("Device at {:?} \r\n", device_address));
        //     let _ = serial.write(b"found_device!\r\n");
        //     // search_state = Some(state);
        //     let mut text: String<64> = String::new();
        //     writeln!(&mut text, "device_addr: {:?}", device_address).unwrap();
        //     let _ = serial.write(text.as_bytes());

        //     if device_address.family_code() != ds18b20::FAMILY_CODE {
        //         // skip other devices
        //         continue;
        //     }
        //     // // You will generally create the sensor once, and save it for later
        //     let sensor = Ds18b20::new::<String<64>>(device_address).unwrap();
        //     let _ = serial.write(b"found_device!\r\n");

        //     // // contains the read temperature, as well as config info such as the resolution used
        //     // let sensor_data = sensor.read_data(&mut one_wire_bus, &mut delay).unwrap();

        //     // serial.write_fmt(format_args!(
        //     //     "Device at {:?} is {}°C",
        //     //     device_address, sensor_data.temperature
        //     // ));
        // }
        // Check for new data
        if usb_dev.poll(&mut [&mut serial]) {
            let mut buf = [0u8; 64];
            match serial.read(&mut buf) {
                Err(_e) => {
                    // Do nothing
                }
                Ok(0) => {
                    // Do nothing
                }
                Ok(count) => {
                    // Convert to upper case
                    buf.iter_mut().take(count).for_each(|b| {
                        b.make_ascii_uppercase();
                    });
                    // Send back to the host
                    let mut wr_ptr = &buf[..count];
                    while !wr_ptr.is_empty() {
                        match serial.write(wr_ptr) {
                            Ok(len) => wr_ptr = &wr_ptr[len..],
                            // On error, just drop unwritten data.
                            // One possible error is Err(WouldBlock), meaning the USB
                            // write buffer is full.
                            Err(_) => break,
                        };
                    }
                }
            }
        }
    }
}

// End of file
