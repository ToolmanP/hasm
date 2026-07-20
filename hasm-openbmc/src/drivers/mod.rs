//! Hardware driver modules.
//!
//! These modules wrap STM32 peripherals into the higher-level pieces used by the
//! BMC services: Ethernet, UART, TF/SD storage, USB MSC, and the power LED.

#[cfg(not(feature = "host-test"))]
pub mod ethernet;
#[cfg(not(feature = "host-test"))]
pub mod uart;
#[cfg(not(feature = "host-test"))]
pub mod tf;
pub mod usb_msc;
#[cfg(not(feature = "host-test"))]
pub mod led;
