# psqc v2.6.0 — 复古汇编与老平台

模板总数 **138 → 150**，新增 `templates/legacy-asm.toml`，覆盖从 8 位家用机到 32 位裸机的经典汇编工程。

## 新增模板（12）

| ID | 平台 | 工具链 |
| --- | --- | --- |
| `masm-dos` | 16 位 DOS `.COM` | MASM 6.11 + link16 + DOSBox |
| `tasm-dos` | 16 位 DOS | Borland TASM / TLINK |
| `dos-com` | 16 位 DOS `.COM` | NASM + Makefile + DOSBox |
| `asm-8086-boot` | 8086 引导扇区 | NASM，512 字节，QEMU 直接启动 |
| `asm-6502` | 6502 通用 ROM | cc65（ca65 / ld65） |
| `asm-nes` | NES / Famicom | ca65 + ld65 + iNES 头 |
| `asm-c64` | Commodore 64 | ACME，BASIC `SYS 2061` 引导 |
| `asm-z80` | ZX Spectrum | sjasmplus，输出 `.sna` |
| `asm-68000` | Motorola 68000 | vasm68k，bin + S-record |
| `asm-arm32` | ARM32 裸机 | arm-none-eabi + QEMU versatilepb |
| `asm-mips` | MIPS32 裸机 | mips-linux-gnu + QEMU malta |
| `asm-gameboy` | Game Boy（DMG） | RGBDS，清 VRAM + 开 LCD |

每个模板都带 README、构建脚本/Makefile，以及可选的运行方式（QEMU / DOSBox / 模拟器）；生成工程本身仍不需要本机安装工具链。

## 使用

```bash
psqc asm-nes my-game
psqc masm-dos hello
psqc search 6502
psqc info asm-gameboy
```

## 其他

- README 模板清单与总数更新为 150。
- 版本号同步至 2.6.0（Cargo / npm / PyPI）。
- 全量测试 39 项通过，`clippy -D warnings` 通过。
