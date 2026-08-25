# 测试说明

本文档说明 HASM-OpenBMC 的测试范围、测试环境、功能测试方法和性能测试结果。

HASM-OpenBMC 是运行在 STM32F407ZG 上的 `no_std` 固件。项目同时包含主机侧 Python 工具、硬件相关固件任务以及可在主机上验证的协议和数据结构逻辑。测试统一分为两类：

- 功能测试：验证代码逻辑、构建状态和真实硬件链路是否正确。
- 性能测试：测量 STM32 USART、Redfish HTTP 和远程 USB 启动路径的实际性能。

| 测试类型 | 是否需要硬件 | 目的 |
| --- | --- | --- |
| Rust 主机测试 | 否 | 验证 USB MSC、SCSI、block cache、FAT16 backend、性能统计状态机和辅助函数。 |
| Python 主机工具测试 | 否 | 验证镜像服务器 Range 解析、镜像选择、UART console 请求和 telnet 数据过滤。 |
| 构建与语法检查 | 否 | 验证主固件、example 固件和 Python 脚本仍可编译。 |
| 硬件功能测试 | 是 | 验证 STM32、树莓派、网络、USB MSC、UART、电源控制和远程镜像的真实链路。 |
| 硬件性能测试 | 是 | 测量 USART 传输时延、Redfish HTTP 时延和远程 USB 启动有效速率。 |

## 测试范围

主机侧测试重点覆盖下列自研逻辑：

- USB MSC Bulk-Only Transport：CBW 解析、CSW 序列化和异常 CBW 保留行为。
- SCSI 透明命令集：`TEST UNIT READY`、`REQUEST SENSE`、`INQUIRY`、`MODE SENSE(6)`、`READ FORMAT CAPACITIES`、`READ CAPACITY(10)`、`READ(10)` 和未知命令处理。
- USB 数据发送失败路径：命令响应阶段失败、`READ(10)` 数据阶段中途失败和 residue 计算。
- Block backend：示例 FAT16 盘的扇区映射、空扇区清零、多扇区读取和默认只读行为。
- Block cache：首次 miss、窗口内 hit、窗口外 reload 和 `read_blocks` 绕过缓存。
- 性能辅助逻辑：连接重试、串口测试帧、百分位统计、30 秒存储测量窗口和速率计算。
- 基础辅助函数：IP/数字格式化和 Redfish power-state JSON 选择。

主机测试不直接覆盖以下硬件行为：

- STM32 外设初始化。
- Embassy 长期运行任务本体。
- 真实 USB endpoint、Ethernet PHY、SDIO/TF 卡和 GPIO 电平。
- RTT/probe-rs 下载运行过程。

这些内容通过固件构建检查和硬件功能测试验证。

## 测试环境

硬件测试环境：

- STM32F407ZG 开发板。
- 树莓派 4B。
- ST-Link 或 DAPLink。
- 以太网直连或同网段连接。
- USB OTG 线。
- UART 连接线。
- PB3/PB4 电源控制线。
- 运行 Python 镜像服务器的主机。

默认网络拓扑：

| 节点或服务 | 地址 | 说明 |
| --- | --- | --- |
| STM32 BMC | `169.254.1.2` | 固件默认管理地址 |
| 主机镜像服务器 | `169.254.1.1` | 主机默认地址 |
| HTTP 管理接口 | `169.254.1.2:80` | 简化 Redfish API |
| UART TCP bridge | `169.254.1.2:2323` | 树莓派串口远程控制台 |
| 镜像服务器 | `169.254.1.1:8000` | HTTP Range 镜像服务 |

## 功能测试

### 运行方法

功能测试包括无需硬件的自动化测试、构建检查和需要开发板的链路测试。建议先在仓库根目录完成自动化检查，再按需运行单项硬件测试。

| 测试 | 命令或入口 | 硬件要求 |
| --- | --- | --- |
| Rust 主机测试 | `cargo test-host` | 无 |
| Python 主机工具测试 | `python3 -m unittest discover -s python/tests` | 无 |
| 主固件构建 | `cargo check -p hasm-openbmc --target thumbv7em-none-eabi` | 无 |
| 全部 example 构建 | `cargo check -p hasm-openbmc --examples --target thumbv7em-none-eabi` | 无 |
| Python 语法检查 | `python3 -m py_compile python/remote_image_server.py python/uart_console.py` | 无 |
| 单项硬件功能测试 | `cargo run -p hasm-openbmc --example <name>` | STM32 及对应接线 |
| 完整远程启动链路 | `cargo run -p hasm-openbmc` | STM32、树莓派、网络、USB、UART 和镜像服务器 |

### Rust 主机测试

测试目的：在不连接开发板的情况下验证自研协议、数据结构和错误处理逻辑，尽早发现不会依赖硬件环境的回归。

运行命令：

```bash
cargo test-host
```

该别名等价于：

```bash
cargo test -p hasm-openbmc --tests \
  --no-default-features --features host-test \
  --target x86_64-unknown-linux-gnu
```

各测试文件的意义：

| 文件 | 测试目的 |
| --- | --- |
| `utils_test.rs` | 验证数字、IP 格式化以及 Redfish 电源状态 JSON 选择。 |
| `transport_test.rs` | 验证 USB MSC CBW/CSW wire format，防止传输层字段解析漂移。 |
| `example_fs_test.rs` | 验证 synthetic FAT16 盘布局、文件内容和只读行为。 |
| `cached_data_test.rs` | 验证 24-sector 缓存窗口的 miss、hit、reload 和旁路读取。 |
| `scsi_cmd_test.rs` | 验证 SCSI 命令响应、数据阶段、越界和发送失败行为。 |
| `performance_test.rs` | 验证性能测试帧、HTTP 响应、百分位和 TCP 连接重试辅助逻辑；其中两个硬件用例默认忽略。 |
| `storage_metrics_test.rs` | 验证第 5 个 READ 开始计时、30 秒冻结、事件累计和速率计算。 |

逐用例结果：

#### utils_test.rs

| 用例 | 步骤 | 预期结果 | 结论 |
| --- | --- | --- | --- |
| `itoa_formats_zero_and_u16_boundaries` | 输入 `0`、个位数、多位数、`u16::MAX` | 输出正确十进制 ASCII | 通过 |
| `u32_to_ascii_formats_zero_and_large_values` | 输入 `0`、`1_000_000`、`u32::MAX` | 输出正确十进制 ASCII | 通过 |
| `format_ip_writes_dotted_decimal_octets` | 输入 `0.0.0.0`、`169.254.1.2`、`255.255.255.255` | 输出 dotted decimal 字符串 | 通过 |
| `dump_system_info_selects_matching_power_state` | 分别传入 `power_on=true/false` | JSON 中 `PowerState` 分别为 `On` 和 `Off` | 通过 |

#### transport_test.rs

该文件只覆盖 USB MSC Bulk-Only Transport 的 CBW/CSW 包结构；SCSI opcode、响应 payload 和 `READ(10)` 数据阶段由 `scsi_cmd_test.rs` 验证。

| 用例 | 步骤 | 预期结果 | 结论 |
| --- | --- | --- | --- |
| `cbw_from_bytes_decodes_little_endian_fields` | 构造含 signature、tag、dtl、flags 和 cmd 的 31 字节 CBW | 字段按 USB MSC 小端格式解析 | 通过 |
| `cbw_from_bytes_clamps_command_length_to_storage_size` | 构造 `cb_len=31` 的 CBW | `cb_len` 限制为 16，避免命令数组越界 | 通过 |
| `cbw_from_bytes_preserves_invalid_signature_for_command_loop_to_reject` | 构造非法 signature CBW | signature 原样保留，后续命令循环可拒绝 | 通过 |
| `csw_to_bytes_serializes_wire_format` | 构造并序列化 CSW | 输出 13 字节 wire format，各字段编码正确 | 通过 |

#### example_fs_test.rs

| 用例 | 步骤 | 预期结果 | 结论 |
| --- | --- | --- | --- |
| `boot_sector_contains_fat16_bpb_fields` | 检查 boot sector 关键 BPB offset | FAT16 参数、容量、卷标和 magic 正确 | 通过 |
| `fat_sector_marks_reserved_clusters_and_file_cluster` | 检查 FAT sector cluster 0/1/2 | reserved cluster 和 `HELLO.TXT` cluster 标记正确 | 通过 |
| `root_dir_exposes_hello_txt_entry` | 检查 root directory entry | 文件名、起始 cluster 和文件大小正确 | 通过 |
| `hello_data_sector_contains_file_contents_and_zero_padding` | 检查文件数据扇区 | 文本正确，剩余字节清零 | 通过 |
| `read_block_serves_sparse_fat16_layout_sectors` | 读取 LBA 0、1、257、513、545 | 返回对应 boot、FAT、root 和 file data | 通过 |
| `read_block_zero_fills_unused_sectors` | 读取未使用 LBA | buffer 被清零 | 通过 |
| `read_blocks_combines_multiple_sector_responses` | 从 LBA 0 连续读取两个扇区 | 返回 boot sector 和 FAT sector | 通过 |
| `default_write_block_keeps_example_device_read_only` | 调用默认 `write_block` | 返回 `Err(())`，保持只读 | 通过 |

#### cached_data_test.rs

| 用例 | 步骤 | 预期结果 | 结论 |
| --- | --- | --- | --- |
| `first_read_block_loads_cache_window_from_requested_lba` | 第一次读取 LBA 7 | 后端加载一次，cache 从 LBA 7 开始 | 通过 |
| `second_read_inside_cache_window_does_not_call_backend_again` | 读取 LBA 10 后再读 LBA 12 | 第二次命中缓存，不重复访问后端 | 通过 |
| `read_outside_cache_window_reloads_from_new_lba` | 读取 LBA 1 后再读 LBA 25 | 超出 24-sector 窗口后重新加载 | 通过 |
| `read_blocks_bypasses_cache_and_delegates_to_inner_backend` | 调用 `read_blocks` 读取 1024 字节 | 直接委托后端，不走单块缓存路径 | 通过 |

#### scsi_cmd_test.rs

| 用例 | 步骤 | 预期结果 | 结论 |
| --- | --- | --- | --- |
| `test_unit_ready_returns_success_without_data_phase` | 发送 `TEST UNIT READY` CBW | 返回成功，无数据阶段 | 通过 |
| `request_sense_writes_fixed_no_sense_response` | 发送 `REQUEST SENSE` CBW | 写出 18 字节 no-sense 响应 | 通过 |
| `request_sense_reports_sink_failure_residue` | 模拟 `REQUEST SENSE` sink 写失败 | 返回失败并保留 residue | 通过 |
| `inquiry_writes_vendor_product_and_revision` | 发送 `INQUIRY` CBW | 返回 vendor、product 和 revision | 通过 |
| `mode_sense_6_advertises_write_protected_media` | 发送 `MODE SENSE(6)` CBW | 返回 write-protected 标记 | 通过 |
| `read_format_capacities_writes_single_formatted_descriptor` | 发送 `READ FORMAT CAPACITIES` CBW | 返回单个 formatted capacity descriptor | 通过 |
| `read_capacity_10_writes_last_lba_and_block_size` | 发送 `READ CAPACITY(10)` CBW | 返回最后 LBA 和 512 字节 sector size | 通过 |
| `capacity_related_commands_report_sink_failure` | 对容量和模式命令模拟 sink 写失败 | 返回失败并保留对应 residue | 通过 |
| `read_10_streams_each_requested_block_to_sink` | 从 LBA 4 读取 2 blocks | 逐扇区访问后端并写入 sink | 通过 |
| `read_10_honors_shorter_data_transfer_length` | 请求 2 blocks，但 dtl 为 700 | 分别写出 512 和 188 字节 | 通过 |
| `read_10_fails_when_request_exceeds_disk_size` | 从 `SECTOR_COUNT` 开始读取 | 越界失败，不访问后端或 sink | 通过 |
| `read_10_fails_when_u32_offset_would_exceed_disk_size` | 从最后一个 sector 读取 2 blocks | end offset 越界并返回失败 | 通过 |
| `read_10_fails_when_backend_read_fails` | 模拟第二个 LBA 后端读取失败 | 返回失败并保留 residue | 通过 |
| `read_10_fails_with_remaining_residue_when_sink_write_fails_mid_transfer` | 模拟第二次 sink 写失败 | 返回失败及剩余未传输字节 | 通过 |
| `write_failure_returns_sink_residue` | 模拟 `INQUIRY` 写响应失败 | 返回失败和 mock residue | 通过 |
| `dispatcher_fails_unknown_command_without_data_phase` | 发送未支持的 `WRITE(10)` opcode | 返回失败且不写数据 | 通过 |

#### performance_test.rs 主机辅助用例

| 用例 | 步骤 | 预期结果 | 结论 |
| --- | --- | --- | --- |
| `serial_request_uses_big_endian_frame_format` | 构造指定序号和 payload 的请求 | 输出正确 magic、序号、长度和 payload | 通过 |
| `percentile_uses_nearest_rank` | 对 1 到 100 微秒样本求 P50/P95/P99 | 返回 50、95、99 微秒 | 通过 |
| `response_body_starts_after_http_headers` | 输入带 header terminator 的 HTTP 响应 | 返回 header 后的 body | 通过 |
| `http_response_finishes_after_content_length_without_waiting_for_eof` | 输入已满足 `Content-Length` 但未 EOF 的响应 | 立即完成，不等待连接 EOF | 通过 |
| `connect_retries_a_temporarily_refused_connection` | 服务端延迟监听 loopback 端口 | 客户端在暂时拒绝后重试成功 | 通过 |

#### storage_metrics_test.rs

| 用例 | 步骤 | 预期结果 | 结论 |
| --- | --- | --- | --- |
| `fifth_scsi_read_starts_and_thirty_seconds_freezes_measurement` | 发出 5 次 READ 并推进到 30 秒 | 前 4 次预热，第 5 次开始，30 秒后冻结 | 通过 |
| `active_window_accumulates_storage_path_events` | 记录 SCSI、HTTP、cache 和失败事件 | 各计数、字节数和时间正确累计 | 通过 |
| `completed_snapshot_derives_printable_performance_values` | 从固定完成快照计算派生值 | USB/HTTP 速率、平均时延和命中率正确 | 通过 |

最近一次运行结果：

```text
44 passed; 0 failed; 2 ignored
```

两个 ignored 用例是需要开发板的 USART 和 Redfish 性能测试，不属于主机自动化失败。

### Python 主机工具测试

测试目的：验证镜像服务器和 UART console 中可脱离硬件执行的请求解析、镜像选择和数据过滤逻辑。

运行命令：

```bash
python3 -m unittest discover -s python/tests
```

| 文件 | 测试目的 |
| --- | --- |
| `test_remote_image_server.py` | 验证闭区间、开放区间和 suffix HTTP Range，拒绝非法范围，并验证初始镜像选择。 |
| `test_uart_console.py` | 验证 HTTP 请求构造、响应 body 提取、容量格式化、连接配置和 telnet negotiation 过滤。 |

逐用例结果：

| 用例 | 步骤 | 预期结果 | 结论 |
| --- | --- | --- | --- |
| `test_exact_range_is_inclusive` | 解析 `bytes=0-511` 和 `bytes=512-1023` | 返回包含首尾字节的闭区间 | 通过 |
| `test_open_ended_range_extends_to_last_byte` | 解析 `bytes=512-` | end 扩展到文件末尾 | 通过 |
| `test_suffix_range_reads_from_tail` | 解析 `bytes=-128`、`bytes=-1` 和超大 suffix | 返回正确文件尾部范围 | 通过 |
| `test_bad_or_out_of_bounds_ranges_are_rejected` | 输入非法或越界 Range | 返回 `None` | 通过 |
| `test_resolve_initial_image_accepts_absolute_path_and_name` | 用绝对路径或文件名选择镜像 | 解析到正确镜像文件 | 通过 |
| `test_body_extracts_response_body_after_header_separator` | 输入完整 HTTP 响应 | 提取 header 后的 body | 通过 |
| `test_body_returns_stripped_input_when_no_headers_exist` | 输入不含 HTTP header 的文本 | 返回去除外围空白的输入 | 通过 |
| `test_format_size_uses_binary_units` | 格式化 B、KiB 和 MiB | 输出人类可读二进制单位 | 通过 |
| `test_build_http_request_uses_compact_content_length` | 构造 Redfish POST 请求 | method、path、Host、长度和 body 正确 | 通过 |
| `test_strip_telnet_negotiation_removes_do_will_sequences` | 输入 IAC DO/WILL 和普通字节 | 过滤 negotiation，保留普通字节 | 通过 |
| `test_strip_telnet_negotiation_preserves_escaped_iac_byte` | 输入 escaped literal `0xff` | 保留一个 literal `0xff` | 通过 |
| `test_strip_telnet_negotiation_removes_subnegotiation_and_dsr` | 输入 telnet subnegotiation 和 ANSI DSR | 过滤控制噪声 | 通过 |
| `test_apply_config_updates_all_connection_defaults` | 传入自定义 host/port | 更新全部连接配置 | 通过 |

最近一次运行结果：

```text
13 passed; 0 failed
```

### 固件与脚本构建检查

测试目的：验证 ARM 专用依赖、主固件入口、所有 example 入口和 Python 脚本在当前源码下仍可构建或解析。该检查不代替真实硬件运行。

运行命令：

```bash
cargo check -p hasm-openbmc --target thumbv7em-none-eabi
cargo check -p hasm-openbmc --examples --target thumbv7em-none-eabi
python3 -m py_compile python/remote_image_server.py python/uart_console.py
```

最近一次检查全部通过。

### 硬件功能测试准备

1. 连接 ST-Link 或 DAPLink。
2. 主机与 STM32 接入同一以太网，建议直连。
3. 为主机网卡配置地址：

```bash
sudo ip addr add 169.254.1.1/16 dev <your-net-iface>
```

4. 需要 USB 测试时，将 STM32 USB FS 连接到主机或树莓派 USB boot 侧。
5. 需要 UART 测试时按下表接线并共地：

| STM32 | 树莓派 | 说明 |
| --- | --- | --- |
| PA10 | TXD | STM32 接收树莓派串口输出 |
| PA9 | RXD | STM32 向树莓派发送串口输入 |

6. 需要电源控制测试时按下表接线并共地：

| STM32 | 树莓派 | 说明 |
| --- | --- | --- |
| PB3 | GPIO 17 | power off / force off 控制 |
| PB4 | GPIO 3 | power on 控制 |

7. 需要远程镜像时准备镜像文件：

```bash
mkdir -p img
cp /path/to/image.img img/raspi_recover.img
```

### Blinky 基础运行测试

测试目的：验证固件下载、时钟初始化、Embassy executor、defmt RTT 日志和 PF6 LED，作为开发板最小运行检查。

运行方法：

```bash
cargo run -p hasm-openbmc --example blinky
```

预期结果：probe-rs 能下载并运行程序，RTT 周期输出 `high`/`low`，PF6 LED 周期闪烁。

### Ethernet 链路测试

测试目的：单独验证 LAN8720 RMII 引脚、PHY、网线和网络 link，便于把网络硬件问题与上层 TCP 服务问题区分开。

运行方法：

```bash
cargo run -p hasm-openbmc --example ethernet
```

预期结果：RTT 输出 `LAN8720 test start`，随后周期出现 `link: true`。若失败，检查网线、主机网卡、RMII 接线、PHY 地址和时钟。

### UART Console 测试

测试目的：验证树莓派 UART、STM32 USART1 和 TCP 2323 bridge 的双向控制台链路。

运行方法：

1. 烧录并保持 UART example 运行：

```bash
cargo run -p hasm-openbmc --example uart_console
```

2. 在另一终端连接 TCP console：

```bash
nc 169.254.1.2 2323
```

也可以使用项目工具：

```bash
python3 python/uart_console.py
```

3. 给树莓派上电或重启。

预期结果：TCP 连接成功并显示树莓派 boot log；连接 PA9 后可以向树莓派输入串口命令。

### Power Control 测试

测试目的：验证 PB3/PB4 active-low pulse、Redfish 风格电源接口和固件内部电源状态。

运行方法：

1. 烧录并保持 power example 运行：

```bash
cargo run -p hasm-openbmc --example power
```

2. 查询系统状态：

```bash
curl http://169.254.1.2/redfish/v1/Systems/1
```

3. 发送上电和强制关机动作：

```bash
curl -X POST http://169.254.1.2/redfish/v1/Systems/1/Actions/ComputerSystem.Reset \
  -H 'Content-Type: application/json' \
  -d '{"ResetType":"On"}'

curl -X POST http://169.254.1.2/redfish/v1/Systems/1/Actions/ComputerSystem.Reset \
  -H 'Content-Type: application/json' \
  -d '{"ResetType":"ForceOff"}'
```

预期结果：HTTP 请求成功，树莓派电源状态相应变化，PF6 LED 与固件内部 power flag 一致。该 power state 是固件内部标记，不等同于独立电压或电流检测。

### Example FAT USB MSC 测试

测试目的：使用固定 synthetic FAT16 backend 验证 USB descriptor、MSC 枚举、CBW/CSW、SCSI READ 和文件系统数据，不受 TF 卡或网络影响。

运行方法：

```bash
cargo run -p hasm-openbmc --example example_fs
```

预期结果：主机识别 USB Mass Storage，盘内出现 `HELLO.TXT`，内容为：

```text
Welcome to 256MB Rust Disk!
```

### TF Card USB MSC 测试

测试目的：验证 SDIO/TF card block backend 与 USB MSC 的组合读取路径。

运行方法：

1. 插入可读 TF 卡。
2. 运行 TF example：

```bash
cargo run -p hasm-openbmc --example tf
```

预期结果：RTT 输出 `TF Card init OK`，主机枚举 USB Mass Storage 并能读取 TF 卡内容。

### Remote Image Server 测试

测试目的：验证主机镜像服务器能够列出和选择镜像，并按 STM32 `RemoteBlockDevice` 所需方式提供 HTTP Range 数据。

运行方法：

1. 启动服务器：

```bash
python3 python/remote_image_server.py --img-dir img
```

2. 在另一终端检查健康状态、镜像列表和单扇区 Range：

```bash
curl http://169.254.1.1:8000/ping
curl http://169.254.1.1:8000/images
curl -v -H 'Range: bytes=0-511' \
  http://169.254.1.1:8000/image -o /tmp/sector0.bin
```

预期结果：`/ping` 成功，`/images` 返回镜像列表，Range 请求返回 `206 Partial Content`，`/tmp/sector0.bin` 为 512 字节。

### 主固件远程启动链路测试

测试目的：验证项目的完整数据路径和控制路径：

```text
host image -> remote_image_server.py -> HTTP Range -> RemoteBlockDevice
-> CachedData -> SCSI READ(10) -> USB MSC -> Raspberry Pi boot
```

运行方法：

1. 启动镜像服务器：

```bash
python3 python/remote_image_server.py --img-dir img
```

2. 在另一终端烧录并保持普通主固件运行：

```bash
cargo run -p hasm-openbmc
```

3. 在第三个终端启动控制台工具：

```bash
python3 python/uart_console.py
```

4. 在菜单中依次执行 health check、image list、image select 和 boot selected image，并观察 UART boot log。

预期结果：STM32 管理接口和镜像服务器均可访问；树莓派重启后枚举 STM32 USB MSC、从远程镜像启动，并通过 UART 输出启动日志。

## 性能测试

### 运行方法

三项性能测试使用三个不同固件入口，必须分别烧录和运行。

| 性能项目 | STM32 固件入口 | 主机侧测试命令 | 额外条件 |
| --- | --- | --- | --- |
| USART 硬件传输时延 | `cargo run -p hasm-openbmc --example serial_performance` | `cargo test-performance serial_console_latency` | PA9 经 1 kΩ 回环到 PA10 |
| Redfish HTTP 时延 | `cargo run -p hasm-openbmc` | `cargo test-performance redfish_http_latency` | 主机能访问 `169.254.1.2:80` |
| 远程 USB 启动路径速率 | `cargo run -p hasm-openbmc --example remote_usb_performance` | 不需要 | 镜像服务器、USB OTG、无 TF 卡树莓派 |

### STM32 USART 硬件传输时延

测试目的：测量 STM32 USART1 发送、硬件回环接收及固件调度构成的 UART 路径 RTT，同时区分主机 TCP/BMC 协议处理开销。该结果不表示树莓派 shell 的端到端响应时延。

接线：断开树莓派 UART，将 `PA9（USART1_TX）→ PA10（USART1_RX）`，并确保不连接会进行换行或终端字符转换的交互式 shell。

运行方法：

```bash
# 终端 1：烧录并保持性能固件运行
cargo run -p hasm-openbmc --example serial_performance

# 终端 2：发起 100 个默认样本
cargo test-performance serial_console_latency
```

测量关系：

```text
总 RTT = 主机收到响应时间 - 主机发送请求时间
UART 路径 RTT = STM32 完成回环接收时间 - STM32 收到测试帧时间
TCP/BMC 开销估算 = 总 RTT - UART 路径 RTT
```

一次在 STM32F407ZG、115200 baud、32 字节载荷和直连网络环境下采集 100 个样本的结果：

| 测量项 | 样本数 | 最小值 | 中位数 | P95 | P99 | 最大值 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 串口总 RTT | 100 | 4.402280 ms | 4.499251 ms | 4.574629 ms | 4.789513 ms | 4.822755 ms |
| UART 路径 RTT | 100 | 2.380 ms | 2.471 ms | 2.502 ms | 2.502 ms | 2.563 ms |
| TCP/BMC 开销估算 | 100 | 1.931280 ms | 2.036439 ms | 2.123476 ms | 2.259755 ms | 2.318513 ms |

该次运行耗时 0.45 秒，结果通过。数据仅用于相同环境下的版本对比，不作为固定门槛。

### Redfish HTTP 时延

测试目的：测量主机从写出 HTTP 请求到读完响应的时间，覆盖 TCP、STM32 HTTP 请求解析和响应传输。每个样本重新建立连接。

运行方法：

```bash
# 终端 1：烧录并保持普通主固件运行
cargo run -p hasm-openbmc

# 终端 2：分别测试三个接口
cargo test-performance redfish_http_latency
```

一次在 STM32F407ZG 和直连网络环境下，每个接口采集 100 个样本的结果：

| 请求 | 样本数 | 最小值 | 中位数 | P95 | P99 | 最大值 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `GET /ping` | 100 | 2.668346 ms | 2.785223 ms | 2.907191 ms | 2.984081 ms | 3.032809 ms |
| `GET /redfish/v1` | 100 | 3.514091 ms | 3.558001 ms | 3.722380 ms | 3.784699 ms | 3.851518 ms |
| `GET /redfish/v1/Systems/1` | 100 | 3.673453 ms | 3.768615 ms | 3.880829 ms | 3.929017 ms | 4.022785 ms |

### 远程 USB 启动路径速率

测试目的：测量树莓派发起 SCSI `READ(10)` 后，STM32 经缓存和 HTTP Range 获取镜像并通过 USB MSC 返回有效载荷的完整路径速率。该结果不是 USB 总线理论带宽。

前置条件：

- 镜像服务器已选择一个可供当前树莓派启动的大镜像。
- STM32 USB OTG 已连接树莓派 USB boot 侧。
- 树莓派已上电且未插 TF 卡，会持续尝试 USB 启动。
- 主机和 STM32 使用“测试环境”中的默认网络地址。

运行方法：

```bash
# 终端 1：启动镜像服务器
python3 python/remote_image_server.py --img img/raspi_recover.img

# 终端 2：烧录、测量、打印并自动退出
cargo run -p hasm-openbmc --example remote_usb_performance
```

固件测量 30 秒内数据传输速率。

| 测量项 | 速率 |
| --- | ---: |
| USB 有效交付速率 | 110,216 bytes/s（约 107.6 KiB/s） |
| HTTP Range 拉取速率 | 133,529 bytes/s（约 130.4 KiB/s） |

USB 有效交付速率表示最终提交给树莓派的有效载荷平均速率；HTTP Range 拉取速率表示 STM32 从镜像服务器读取数据的平均速率。测试结果覆盖到 STM32 USB Device 提交数据的边界，不表示树莓派操作系统或应用已经处理完数据。
