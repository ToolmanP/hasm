//! UART hardware-in-the-loop latency measurement service.
//!
//! The dedicated `serial_performance` firmware runs this service instead of the
//! interactive console on port 2323, sends each framed payload through UART,
//! waits for an external echo, and reports the UART-path RTT measured by the
//! STM32 monotonic clock. The host measures total RTT around the same request.

use embassy_net::{Stack, tcp::TcpSocket};
use embassy_stm32::usart::BufferedUart;
use embassy_time::{Duration, Instant, with_timeout};
use embedded_io_async::{Read, Write};

use crate::consts::PERFORMANCE_PORT;

const REQUEST_MAGIC: [u8; 4] = *b"HSP1";
const RESPONSE_MAGIC: [u8; 4] = *b"HSR1";
const MAX_PAYLOAD_LEN: usize = 256;
const UART_ROUND_TRIP_TIMEOUT: Duration = Duration::from_secs(2);

#[embassy_executor::task]
pub async fn serial_performance_task(mut uart: BufferedUart<'static>, stack: Stack<'static>) -> ! {
    let mut socket_rx_buffer = [0u8; 1024];
    let mut socket_tx_buffer = [0u8; 1024];

    loop {
        let mut socket = TcpSocket::new(stack, &mut socket_rx_buffer, &mut socket_tx_buffer);
        if socket.accept(PERFORMANCE_PORT).await.is_err() {
            continue;
        }

        let (mut uart_tx, mut uart_rx) = uart.split_ref();
        loop {
            let mut request_header = [0u8; 10];
            if socket.read_exact(&mut request_header).await.is_err() {
                break;
            }
            if request_header[0..4] != REQUEST_MAGIC {
                break;
            }

            let payload_len = u16::from_be_bytes([request_header[8], request_header[9]]) as usize;
            if payload_len == 0 || payload_len > MAX_PAYLOAD_LEN {
                break;
            }

            let mut payload = [0u8; MAX_PAYLOAD_LEN];
            if socket
                .read_exact(&mut payload[..payload_len])
                .await
                .is_err()
            {
                break;
            }

            let started = Instant::now();
            let uart_round_trip = async {
                uart_tx
                    .write_all(&payload[..payload_len])
                    .await
                    .map_err(|_| ())?;
                uart_rx
                    .read_exact(&mut payload[..payload_len])
                    .await
                    .map_err(|_| ())?;
                Ok::<(), ()>(())
            };
            if !matches!(
                with_timeout(UART_ROUND_TRIP_TIMEOUT, uart_round_trip).await,
                Ok(Ok(()))
            ) {
                break;
            }
            let uart_rtt_us = started.elapsed().as_micros();

            let mut response_header = [0u8; 18];
            response_header[0..4].copy_from_slice(&RESPONSE_MAGIC);
            response_header[4..8].copy_from_slice(&request_header[4..8]);
            response_header[8..16].copy_from_slice(&uart_rtt_us.to_be_bytes());
            response_header[16..18].copy_from_slice(&(payload_len as u16).to_be_bytes());
            if socket.write_all(&response_header).await.is_err()
                || socket.write_all(&payload[..payload_len]).await.is_err()
            {
                break;
            }
        }

        socket.abort();
        let _ = socket.flush().await;
    }
}
