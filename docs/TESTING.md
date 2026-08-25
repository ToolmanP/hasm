# 测试说明

本文档说明 HASM-OpenBMC 的测试范围、测试环境、单元测试用例、整体功能测试步骤和当前测试结论。

HASM-OpenBMC 是运行在 STM32F407ZG 上的 `no_std` 固件。项目同时包含主机侧 Python 工具、硬件相关固件任务和可在主机上执行的协议/数据结构逻辑。因此测试分为两类：

- 主机侧单元/集成测试：不需要硬件，用 mock 数据验证自研协议逻辑。
- 整体功能测试：需要 STM32、树莓派、以太网、USB、串口和电源控制接线，用于验证真实硬件链路。

本文档包含以下测试类型和目的：

| 测试类型 | 是否需要硬件 | 目的 |
|---|---|---|
| Rust 主机侧单元/集成测试 | 否 | 用 mock 后端验证 USB MSC、SCSI、block cache、示例 FAT16 backend 和基础辅助函数。 |
| Python 主机工具单元测试 | 否 | 验证镜像服务器 Range 解析、镜像选择、UART console HTTP 请求构造和 telnet negotiation 过滤。 |
| 构建和语法检查 | 否 | 验证固件、示例固件和 Python 脚本在当前源码下仍可编译或通过语法检查。 |
| 示例固件运行测试 | 是 | 说明 `hasm-openbmc/examples/` 下各 example 如何上板运行，以及分别验证哪条硬件链路。 |
| 整体功能测试 | 是 | 验证主机、STM32 BMC 和树莓派之间的完整远程管理链路，包括网络、USB MSC、串口、电源控制和远程镜像。 |
| 硬件性能测试 | 是 | 测量串口控制台 RTT、Redfish HTTP 响应时延和主机侧镜像 Range 拉取速率。 |

## 测试范围

主机侧测试重点覆盖下列自研逻辑：

- USB MSC Bulk-Only Transport：CBW 解析、CSW 序列化、异常 CBW 保留行为。
- SCSI 透明命令集：`TEST UNIT READY`、`REQUEST SENSE`、`INQUIRY`、`MODE SENSE(6)`、`READ FORMAT CAPACITIES`、`READ CAPACITY(10)`、`READ(10)` 和未知命令处理。
- USB 数据发送失败路径：命令响应阶段失败、`READ(10)` 数据阶段中途失败、residue 计算。
- Block backend：示例 FAT16 盘的扇区映射、空扇区清零、多扇区读取、默认只读行为。
- Block cache：首次 miss、窗口内 hit、窗口外 reload、`read_blocks` 绕过缓存。
- 少量基础辅助函数：IP/数字格式化和 Redfish power-state JSON 选择。

不作为主机侧单元测试重点：

- STM32 外设初始化。
- Embassy forever task 本体。
- 真实 USB endpoint、Ethernet PHY、SDIO/TF 卡、GPIO 电平。
- RTT/probe-rs 下载运行流程。

这些内容通过构建检查和整体功能测试验证。

## 测试环境

硬件测试环境：

- STM32F407ZG 开发板。
- 树莓派 4B。
- ST-Link 或 DAPLink。
- 以太网直连或同网段连接。
- USB OTG 线。
- UART 连接线。
- PB3/PB4 电源控制线。
- 主机侧镜像服务器。

默认网络拓扑：

| 节点 | 地址 | 说明 |
|---|---|---|
| STM32 BMC | `169.254.1.2` | 固件默认管理地址 |
| 主机镜像服务器 | `169.254.1.1` | Python image server 地址 |
| HTTP 管理接口 | `169.254.1.2:80` | 简化 Redfish API |
| UART TCP bridge | `169.254.1.2:2323` | 树莓派串口远程控制台 |
| 镜像服务器 | `169.254.1.1:8000` | HTTP Range 镜像服务 |

## 命令说明

使用以下命令运行主机侧测试：

```bash
cargo test-host
```

等价于：

```bash
cargo test -p hasm-openbmc --tests --no-default-features --features host-test --target x86_64-unknown-linux-gnu
```

使用以下命令生成覆盖率报告，报告将会输出至`target/coverage/tarpaulin-report.html`：

```bash
cargo coverage-host
```

等价于：

```bash
cargo tarpaulin -p hasm-openbmc --tests --no-default-features --features host-test --target x86_64-unknown-linux-gnu --out Html --output-dir target/coverage
```

硬件性能测试使用单独入口，默认测试套件不会运行这些用例：

```bash
cargo test-performance
```

性能用例带有 `#[ignore]`，需要真实 BMC、UART 回环和镜像服务器。运行时使用单线程，避免多个用例同时占用实验设备。

## 单元测试用例

当前主机侧测试文件位于 `hasm-openbmc/tests/`：

| 文件 | 测试目标 |
|---|---|
| `utils_test.rs` | 小型格式化和 Redfish JSON 选择 |
| `transport_test.rs` | USB MSC CBW/CSW transport |
| `example_fs_test.rs` | 示例 FAT16 block device |
| `cached_data_test.rs` | block cache 行为 |
| `scsi_cmd_test.rs` | SCSI command dispatcher 和响应数据 |
| `performance_test.rs` | 串口、Redfish 和镜像服务器硬件性能测试；另含帧格式、百分位和 HTTP body 解析的主机测试 |
| `common/mod.rs` | 测试用同步 executor |

Python 主机工具测试文件位于 `python/tests/`：

| 文件 | 测试目标 |
|---|---|
| `test_remote_image_server.py` | HTTP Range 解析和镜像选择 |
| `test_uart_console.py` | HTTP 请求构造、响应 body 提取、telnet negotiation 过滤、连接配置 |

### utils_test.rs

| 用例 | 步骤 | 预期结果 | 结论 |
|---|---|---|---|
| `itoa_formats_zero_and_u16_boundaries` | 输入 `0`、个位数、多位数、`u16::MAX` | 输出正确十进制 ASCII | 通过 |
| `u32_to_ascii_formats_zero_and_large_values` | 输入 `0`、`1_000_000`、`u32::MAX` | 输出正确十进制 ASCII | 通过 |
| `format_ip_writes_dotted_decimal_octets` | 输入 `0.0.0.0`、`169.254.1.2`、`255.255.255.255` | 输出 dotted decimal 字符串 | 通过 |
| `dump_system_info_selects_matching_power_state` | 分别传入 `power_on=true/false` | JSON 中 `PowerState` 分别为 `On` 和 `Off` | 通过 |

### transport_test.rs

`transport_test.rs` 只覆盖 USB MSC Bulk-Only Transport 层，也就是 CBW/CSW 包结构。它不负责验证 SCSI opcode 的语义解析；SCSI 命令分发、响应 payload 和 `READ(10)` 数据阶段在 `scsi_cmd_test.rs` 中验证。

| 用例 | 步骤 | 预期结果 | 结论 |
|---|---|---|---|
| `cbw_from_bytes_decodes_little_endian_fields` | 构造 31 字节 CBW，填入 signature、tag、dtl、flags、cmd | 字段按 USB MSC 小端格式解析 | 通过 |
| `cbw_from_bytes_clamps_command_length_to_storage_size` | 构造 `cb_len=31` 的 CBW | `cb_len` 被限制为 16，避免命令数组越界 | 通过 |
| `cbw_from_bytes_preserves_invalid_signature_for_command_loop_to_reject` | 构造非法 signature CBW | signature 原样保留，后续命令循环可识别异常 | 通过 |
| `csw_to_bytes_serializes_wire_format` | 构造 CSW 并序列化 | 输出 13 字节 wire format，signature/tag/residue 小端，status 单字节 | 通过 |

### example_fs_test.rs

| 用例 | 步骤 | 预期结果 | 结论 |
|---|---|---|---|
| `boot_sector_contains_fat16_bpb_fields` | 检查 boot sector 关键 BPB offset | FAT16 参数、容量、卷标、magic 正确 | 通过 |
| `fat_sector_marks_reserved_clusters_and_file_cluster` | 检查 FAT sector cluster 0/1/2 | reserved cluster 和 `HELLO.TXT` cluster 标记正确 | 通过 |
| `root_dir_exposes_hello_txt_entry` | 检查 root directory entry | 文件名 `HELLO.TXT`、起始 cluster、文件大小正确 | 通过 |
| `hello_data_sector_contains_file_contents_and_zero_padding` | 检查文件数据扇区 | 文本内容正确，剩余字节清零 | 通过 |
| `read_block_serves_sparse_fat16_layout_sectors` | 调用 `read_block` 读取 LBA 0、1、257、513、545 | 返回 boot sector、FAT、root dir、file data | 通过 |
| `read_block_zero_fills_unused_sectors` | 调用 `read_block` 读取未使用 LBA | buffer 被清零 | 通过 |
| `read_blocks_combines_multiple_sector_responses` | 从 LBA 0 连续读取两个扇区 | 第一个扇区为 boot sector，第二个为 FAT sector | 通过 |
| `default_write_block_keeps_example_device_read_only` | 调用默认 `write_block` | 返回 `Err(())`，保持只读 | 通过 |

### cached_data_test.rs

| 用例 | 步骤 | 预期结果 | 结论 |
|---|---|---|---|
| `first_read_block_loads_cache_window_from_requested_lba` | 第一次读取 LBA 7 | 后端 `read_blocks` 被调用一次，cache 从 LBA 7 开始加载 | 通过 |
| `second_read_inside_cache_window_does_not_call_backend_again` | 读取 LBA 10 后再读 LBA 12 | 第二次读取命中缓存，不重复调用后端 | 通过 |
| `read_outside_cache_window_reloads_from_new_lba` | 读取 LBA 1 后再读 LBA 25 | 超出 24-sector 窗口后重新加载 | 通过 |
| `read_blocks_bypasses_cache_and_delegates_to_inner_backend` | 调用 `read_blocks` 读取 1024 字节 | mock 后端记录 `read_blocks_calls=1` 且 `read_block_calls=0`，证明直接委托后端，不走单块缓存路径 | 通过 |

### scsi_cmd_test.rs

| 用例 | 步骤 | 预期结果 | 结论 |
|---|---|---|---|
| `test_unit_ready_returns_success_without_data_phase` | 发送 `TEST UNIT READY` CBW | 返回成功，无数据阶段 | 通过 |
| `request_sense_writes_fixed_no_sense_response` | 发送 `REQUEST SENSE` CBW | 写出 18 字节 no-sense 响应 | 通过 |
| `request_sense_reports_sink_failure_residue` | mock sink 在 `REQUEST SENSE` 写出时失败 | 返回失败并保留 residue | 通过 |
| `inquiry_writes_vendor_product_and_revision` | 发送 `INQUIRY` CBW | 返回 vendor/product/revision 字段 | 通过 |
| `mode_sense_6_advertises_write_protected_media` | 发送 `MODE SENSE(6)` CBW | 返回 write-protected medium 标记 | 通过 |
| `read_format_capacities_writes_single_formatted_descriptor` | 发送 `READ FORMAT CAPACITIES` CBW | 返回单个 formatted capacity descriptor | 通过 |
| `read_capacity_10_writes_last_lba_and_block_size` | 发送 `READ CAPACITY(10)` CBW | 返回最后 LBA 和 512 字节 sector size | 通过 |
| `capacity_related_commands_report_sink_failure` | 对容量/模式命令模拟 sink 写失败 | 返回失败并保留对应 residue | 通过 |
| `read_10_streams_each_requested_block_to_sink` | 发送 `READ(10)`，从 LBA 4 读 2 blocks | 逐扇区调用后端并写入 sink | 通过 |
| `read_10_honors_shorter_data_transfer_length` | `READ(10)` 请求 2 blocks，但 dtl 为 700 | 第一块写 512 字节，第二块只写 188 字节 | 通过 |
| `read_10_fails_when_request_exceeds_disk_size` | 从 `SECTOR_COUNT` 开始读取 | 越界失败，不访问后端，不写 sink | 通过 |
| `read_10_fails_when_u32_offset_would_exceed_disk_size` | 从最后一个 sector 读 2 blocks | end offset 超出磁盘大小，返回失败 | 通过 |
| `read_10_fails_when_backend_read_fails` | mock block backend 在第二个 LBA 失败 | 返回失败，已写出第一块，residue 为总 dtl | 通过 |
| `read_10_fails_with_remaining_residue_when_sink_write_fails_mid_transfer` | mock sink 在第二次写入失败 | 返回失败，residue 为剩余未传输字节 | 通过 |
| `write_failure_returns_sink_residue` | `INQUIRY` 写响应时 mock sink 失败 | 返回失败和 mock residue | 通过 |
| `dispatcher_fails_unknown_command_without_data_phase` | 发送未支持的 `WRITE(10)` opcode | 返回失败，无数据写出 | 通过 |

### Python 网络和串口测试

| 用例 | 步骤 | 预期结果 | 结论 |
|---|---|---|---|
| `test_exact_range_is_inclusive` | 解析 `bytes=0-511`、`bytes=512-1023` | 返回包含首尾字节的闭区间 | 通过 |
| `test_open_ended_range_extends_to_last_byte` | 解析 `bytes=512-` | end 自动扩展到文件最后一个字节 | 通过 |
| `test_suffix_range_reads_from_tail` | 解析 `bytes=-128`、`bytes=-1`、超大 suffix | 返回文件尾部范围，超大 suffix 从 0 开始 | 通过 |
| `test_bad_or_out_of_bounds_ranges_are_rejected` | 输入非法或越界 Range | 返回 `None`，后续 HTTP handler 可返回错误 | 通过 |
| `test_resolve_initial_image_accepts_absolute_path_and_name` | 用绝对路径或文件名选择镜像 | 解析到镜像列表中的正确文件 | 通过 |
| `test_build_http_request_uses_compact_content_length` | 构造 Redfish POST 请求 | method/path/Host/Content-Length/body 正确 | 通过 |
| `test_body_extracts_response_body_after_header_separator` | 输入完整 HTTP 响应字符串 | 提取 header 后的 body | 通过 |
| `test_format_size_uses_binary_units` | 格式化 B/KiB/MiB | 输出人类可读二进制单位 | 通过 |
| `test_strip_telnet_negotiation_removes_do_will_sequences` | 输入 IAC DO/WILL negotiation + 普通串口字节 | negotiation 被过滤，普通字节保留 | 通过 |
| `test_strip_telnet_negotiation_preserves_escaped_iac_byte` | 输入 escaped literal `0xff` | 保留一个 literal `0xff` | 通过 |
| `test_strip_telnet_negotiation_removes_subnegotiation_and_dsr` | 输入 telnet subnegotiation 和 ANSI DSR | 噪声被过滤 | 通过 |
| `test_apply_config_updates_all_connection_defaults` | 传入自定义 host/port 参数 | 全局连接配置被更新 | 通过 |

## 单元测试步骤

1. 进入仓库根目录。

2. 运行主机侧测试。

```bash
cargo test-host
```

3. 确认输出中所有 integration tests 通过。

当前结论：

```text
36 passed; 0 failed
```

运行 Python 主机工具测试：

```bash
python3 -m unittest discover -s python/tests
```

当前结论：

```text
13 passed; 0 failed
```

## 构建测试

### 固件编译检查

步骤：

```bash
cargo check -p hasm-openbmc --target thumbv7em-none-eabi
```

预期结果：

- 编译通过。
- 所有 ARM firmware-only 依赖可解析。
- `host-test` 的 mock 类型不会影响固件构建。

### Python 脚本语法检查

步骤：

```bash
python3 -m py_compile python/remote_image_server.py python/uart_console.py
```

预期结果：

- 命令退出码为 0。
- Python 工具源码语法可编译。

当前结论：通过。

说明：该检查只验证 Python 源码语法，不启动镜像服务器、不连接串口或开发板，也不验证 `aiohttp` 等运行时依赖是否已安装。HTTP Range 解析、HTTP 请求构造和 telnet negotiation 过滤由 `python/tests/` 下的单元测试覆盖；真实网络和串口行为在整体功能测试阶段验证。

## 硬件性能测试

性能测试位于 `hasm-openbmc/tests/performance_test.rs`。测试结果会输出样本数、最小值、中位数、P95、P99 和最大值；第一版只验证协议和响应完整性，不对易受网络、主机调度影响的性能数据设置严格门槛。

### 测试准备

1. 烧录启用性能测试服务的固件：

```bash
cargo run -p hasm-openbmc --features performance-test
```

该 feature 会在 TCP `2323` 上运行串口测量协议，替代普通交互式 UART console。正常固件不启用此服务。

2. 为 UART 提供原样回显。最简单的实验接线是先断开树莓派 UART，再把 STM32 的 PA9（TX）连接到 PA10（RX）。也可以连接运行二进制串口 echo 程序的外部设备。

3. 启动镜像服务器：

```bash
python3 python/remote_image_server.py
```

4. 运行性能测试：

```bash
cargo test-performance
```

可以通过环境变量调整地址、样本数和请求大小：

```bash
BMC_HOST=169.254.1.2 \
IMAGE_HOST=169.254.1.1 \
PERF_SAMPLES=100 \
PERF_SERIAL_BYTES=32 \
PERF_IMAGE_BYTES=1048576 \
PERF_IMAGE_SAMPLES=10 \
cargo test-performance
```

### 串口控制台时延

主机为每个请求记录发送前后的总 RTT；BMC 在收到完整测试帧后记录 `T1`，完成 UART 发送和回显接收后记录 `T2`，并把 `T2 - T1` 返回给主机。同一请求产生三个结果：

```text
总 RTT = 主机收到响应时间 - 主机发送请求时间
UART 路径 RTT = T2 - T1
Telnet/BMC 开销估算 = 总 RTT - UART 路径 RTT
```

UART 路径 RTT 包含 UART 双向传输、回显设备响应和 BMC 内部调度；相减结果包含主机 TCP、网络和 BMC TCP 请求处理，因此二者均为对应路径的工程测量值，不代表单个硬件模块的纯理论时延。

单次 UART 往返等待上限为 2 秒。未连接回环、回显长度不足或设备中途断开时，BMC 会结束当前测量连接并重新监听；主机测试会报告本次读超时，修复接线后可直接重新运行。

### Redfish HTTP 时延

测试分别请求 `/ping`、`/redfish/v1` 和 `/redfish/v1/Systems/1`。每个样本重新建立 TCP 连接，并测量从写出请求到读完 `Connection: close` 响应的时间，结果包含 TCP、BMC HTTP 解析和响应传输。

### 镜像服务器拉取速率

测试主机直接向 `python/remote_image_server.py` 的 `/image` 发送 HTTP Range 请求，校验 `206` 响应和 body 长度，再按响应字节数除以耗时计算吞吐率。该结果衡量测试主机从镜像服务器拉取镜像的速率，不包含 STM32 `RemoteBlockDevice`、缓存或 USB MSC 路径。

### 示例固件构建检查

步骤：

```bash
cargo check -p hasm-openbmc --examples --target thumbv7em-none-eabi
```

预期结果：

- 所有示例可编译。
- 示例引用的驱动和服务接口未漂移。

说明：示例运行仍需真实硬件。

## 整体功能测试

整体功能测试需要真实硬件，目标是验证主机、STM32 BMC 和树莓派之间的完整链路。

### 测试前准备

1. 连接 ST-Link 或 DAPLink。
2. 主机与 STM32 接入同一以太网，建议直连。
3. 主机配置 IP：

```bash
sudo ip addr add 169.254.1.1/16 dev <your-net-iface>
```

4. 连接 USB OTG：STM32 USB FS 到树莓派 USB boot 侧。
5. 连接 UART：

| STM32 | 树莓派 | 说明 |
|---|---|---|
| PA10 | TXD | STM32 接收树莓派串口输出 |
| PA9 | RXD | 可选，STM32 向树莓派发送串口输入 |

6. 连接电源控制：

| STM32 | 树莓派 | 说明 |
|---|---|---|
| PB3 | GPIO 17 | power off / force off 控制 |
| PB4 | GPIO 3 | power on 控制 |

7. 准备镜像文件：

```bash
mkdir -p img
cp /path/to/image.img img/raspi_recover.img
```

### Blinky 基础运行测试

目的：验证固件下载、时钟初始化、Embassy executor、defmt RTT 日志和 PF6 LED。

步骤：

```bash
cargo run -p hasm-openbmc --example blinky
```

观察项：

- probe-rs 能下载并运行程序。
- RTT 日志周期输出 `high` / `low`。
- PF6 LED 周期闪烁。

预期结论：

- 下载链路正常。
- 基础运行环境正常。

### Ethernet 链路测试

目的：验证 LAN8720 RMII 引脚、PHY、电缆和网络 link 状态。

步骤：

```bash
cargo run -p hasm-openbmc --example ethernet
```

观察项：

- RTT 日志输出 `LAN8720 test start`。
- `link: true` 周期出现。

预期结论：

- Ethernet PHY 初始化成功。
- 网络链路正常。

若失败：

- 检查网线和主机网卡状态。
- 检查 RMII 接线。
- 检查 PHY 地址和时钟。

### UART Console 测试

目的：验证 STM32 到树莓派串口链路，以及 TCP 2323 bridge。

步骤：

1. 运行 UART 示例：

```bash
cargo run -p hasm-openbmc --example uart_console
```

2. 在主机连接 TCP console：

```bash
nc 169.254.1.2 2323
```

或使用项目工具：

```bash
python3 python/uart_console.py
```

3. 给树莓派上电或重启。

观察项：

- TCP 连接可以建立。
- 能看到树莓派 boot log。
- 如果连接 PA9，可以输入串口命令。

预期结论：

- PA10/PA9 串口接线正确。
- TCP bridge 可用。

### Power Control 测试

目的：验证 PB3/PB4 active-low pulse 和 HTTP 电源控制接口。

步骤：

1. 运行 power 示例：

```bash
cargo run -p hasm-openbmc --example power
```

2. 查询系统状态：

```bash
curl http://169.254.1.2/redfish/v1/Systems/1
```

3. 发送上电动作：

```bash
curl -X POST http://169.254.1.2/redfish/v1/Systems/1/Actions/ComputerSystem.Reset \
  -H 'Content-Type: application/json' \
  -d '{"ResetType":"On"}'
```

4. 发送强制关机动作：

```bash
curl -X POST http://169.254.1.2/redfish/v1/Systems/1/Actions/ComputerSystem.Reset \
  -H 'Content-Type: application/json' \
  -d '{"ResetType":"ForceOff"}'
```

观察项：

- HTTP 返回成功。
- 树莓派电源状态发生变化。
- PF6 LED 状态与固件内部 power flag 变化一致。

预期结论：

- HTTP power endpoint 可用。
- PB3/PB4 脉冲输出有效。

说明：当前 power state 主要是固件内部标记，不等同于独立电压/电流检测。

### Example FAT USB MSC 测试

目的：验证 USB MSC 枚举、SCSI 响应和 synthetic FAT16 盘。

步骤：

```bash
cargo run -p hasm-openbmc --example example_fs
```

在主机或树莓派侧观察 USB mass storage 枚举。

预期结果：

- 系统识别到 USB Mass Storage 设备。
- 盘内可见 `HELLO.TXT`。
- 文件内容为：

```text
Welcome to 256MB Rust Disk!
```

预期结论：

- USB descriptor、CBW/CSW、SCSI READ 和 FAT16 synthetic backend 可用。

### TF Card USB MSC 测试

目的：验证 SDIO/TF card backend 与 USB MSC 的组合路径。

步骤：

1. 插入可读 TF 卡。
2. 运行 TF 示例：

```bash
cargo run -p hasm-openbmc --example tf
```

观察项：

- RTT 日志输出 `TF Card init OK`。
- 主机枚举 USB Mass Storage。
- 能读取 TF 卡内容。

预期结论：

- SDIO 初始化和读块路径正常。
- TF backend 可作为 USB MSC 后端使用。

### Remote Image Server 测试

目的：验证主机侧镜像服务器可以列出镜像、切换镜像并支持 HTTP Range。

步骤：

1. 启动镜像服务器：

```bash
python3 python/remote_image_server.py --img-dir img
```

2. 健康检查：

```bash
curl http://169.254.1.1:8000/ping
```

3. 查询镜像列表：

```bash
curl http://169.254.1.1:8000/images
```

4. 测试 Range 读取：

```bash
curl -v -H 'Range: bytes=0-511' http://169.254.1.1:8000/image -o /tmp/sector0.bin
```

观察项：

- `/ping` 返回成功。
- `/images` 返回镜像列表。
- Range 请求返回 `206 Partial Content`。
- `/tmp/sector0.bin` 大小为 512 字节。

预期结论：

- 远程镜像服务满足 STM32 `RemoteBlockDevice` 的读取要求。

### 主固件远程启动链路测试

目的：验证完整链路：

```text
host image -> remote_image_server.py -> HTTP Range -> RemoteBlockDevice
-> CachedData -> SCSI READ(10) -> USB MSC -> Raspberry Pi boot
```

步骤：

1. 启动镜像服务器：

```bash
python3 python/remote_image_server.py --img-dir img
```

2. 烧录并运行主固件：

```bash
cargo run -p hasm-openbmc
```

3. 启动控制台工具：

```bash
python3 python/uart_console.py
```

4. 在菜单中执行：

- health check。
- image list。
- image select。
- boot selected image。

5. 观察 UART boot log。

预期结果：

- STM32 HTTP 管理接口可访问。
- 镜像服务器可访问。
- 树莓派重启后枚举 STM32 USB MSC。
- 树莓派从远程镜像启动。
- UART 控制台能看到启动日志。

预期结论：

- 主数据路径和控制路径可用。
