#![no_std]
#![no_main]

//! Dedicated firmware for STM32 USART hardware-loopback measurements.

use defmt::*;
use embassy_executor::Spawner;
use hasm_openbmc::{
    consts::UART_BAUDRATE,
    drivers::{ethernet::ethernet_device, uart::uart_init},
    hal::init::sys_init,
    net::{init_eth_stack, net_task},
    services::performance::serial_performance_task,
};
use {defmt_rtt as _, panic_probe as _};

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    let p = sys_init();
    let eth_device = ethernet_device(
        p.ETH, p.PA1, p.PA2, p.PC1, p.PA7, p.PC4, p.PC5, p.PG13, p.PG14, p.PG11,
    );
    let (stack, runner) = init_eth_stack(eth_device);
    stack.wait_config_up().await;
    unwrap!(spawner.spawn(net_task(runner)));

    let uart = uart_init(p.USART1, p.PA10, p.PA9, UART_BAUDRATE);
    unwrap!(spawner.spawn(serial_performance_task(uart, stack)));
    info!("serial performance firmware ready");
}
