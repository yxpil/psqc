## psqc 2.4.0 — 嵌入式与主流生态补齐

内置模板从 **115 → 138**，新增 23 个可直接命令行生成的工程形态。

### 单片机 / 嵌入式（11）

| 模板 | 说明 |
| --- | --- |
| `micropython` | MicroPython 固件：ESP32 / RP2040，`config.py` 换板、`mpremote` 一键部署 |
| `circuitpython` | CircuitPython：`code.py` + `settings.toml` + circup 依赖 |
| `esp-idf` | ESP-IDF 原生 C 工程：CMake 组件、FreeRTOS 任务、sdkconfig |
| `stm32-platformio` | STM32F103 + STM32Cube HAL，PlatformIO 编译烧录 |
| `pico-sdk` | 树莓派 Pico SDK：CMake、USB stdio、UF2 |
| `zephyr-app` | Zephyr RTOS：west、devicetree、native_sim |
| `arduino-lib` | 标准 Arduino 库：library.properties + examples + keywords |
| `avr-bare` | ATmega328P 寄存器裸机：Timer0 毫秒、avrdude |
| `8051-sdcc` | STC89C52 + SDCC + stcgal，兼容 Keil C51 |
| `fpga-verilog` | iCE40：Verilog、testbench、yosys/nextpnr/icepack |
| `embassy-rust` | Embassy 异步 Rust：RP2040、defmt、probe-rs |

### 其他此前缺失的主流形态（12）

`cuda-project`、`r-project`、`clojure-app`、`bash-cli`、`powershell-module`、`wordpress-plugin`、`blender-addon`、`gradio-app`、`helm-chart`、`ansible-role`、`latex-paper`、`typst-doc`。

### 验证

- 23 个模板全部实际生成通过，无未知占位符告警
- Python 模板 `ast.parse`、Bash 模板 `bash -n` 并实跑、PowerShell `[Parser]::ParseFile`、`CMakePresets.json` 解析均通过
- `cargo test` 34 项、`cargo clippy -D warnings` 通过
- 模糊搜索命中：`psqc search mirorpython` → `micropython`

安装：`npm i -g psqc-cli` / `pip install psqc` / `scripts/install.sh`
