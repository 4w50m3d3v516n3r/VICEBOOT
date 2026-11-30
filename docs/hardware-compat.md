# Hardware compatibility

Results on real PCs. One row per machine and test; newest first. Probe reports per machine are in
`docs/hardware/`.

## Machines

| Name | What we know | Probe report |
|---|---|---|
| DESKTOP-ORION | Desktop: Gigabyte B760M GAMING X DDR4 (BIOS F19), i5-13400F, RTX 3060, RTL8125 2.5GbE, ALC897 | `docs/hardware/desktop-orion.md` |
| LAPTOP-VEGA | **Model not recorded yet** (owner photo 2026-11-30). From the boot log: 28 logical CPUs (Raptor Lake hybrid, HX-class), 32 GB RAM, Intel iGPU `8086:a788`, Intel xHCI `8086:7a60`, Intel audio `8086:7a50` (PCI class 04.01), NVMe `15b7:5044`, SATA AHCI `8086:7a63`, RTL8168 Ethernet `10ec:8168`, RTL8852BE WLAN `10ec:b852`, 1920×1080 panel | missing (run `tools/hwprobe.ps1` on it) |

## Boot results

| Date | Machine | Image | Firmware | Result | Notes |
|---|---|---|---|---|---|
| 2026-11-30 | LAPTOP-VEGA | Phase 2 + SMP/reclaim, `viceboot-debug.img` | UEFI | **PASS** | 28/28 CPUs online (x2APIC, non-contiguous APIC IDs 0…94), TSC 2304 MHz trusted (matches CPUID 0x15), HPET 19.2 MHz, 32 GB, 171 MiB bootloader memory reclaimed, 21 PCI functions via ECAM (incl. behind bridges), 1920×1080×32. No panic. Owner photo. |
| 2026-11-30 | **not confirmed** (recorded as DESKTOP-ORION, may have been LAPTOP-VEGA) | Phase 1 test pattern | not recorded | **PASS**: test pattern shown | Owner: "boots and shows the screen". |

## Driver matrix (planned support vs. seen hardware)

| Device | Seen on | Planned phase | Status / risk |
|---|---|---|---|
| Intel xHCI `8086:7a60` | DESKTOP-ORION, LAPTOP-VEGA | 3 | planned |
| NVMe `1e4b:1202`, `15b7:5044` | DESKTOP-ORION, LAPTOP-VEGA | 4b | planned |
| AHCI `8086:7a62`, `8086:7a63` | DESKTOP-ORION, LAPTOP-VEGA | 4b | planned |
| Intel HDA `8086:7a50` + ALC897 | DESKTOP-ORION (class 04.03) | 6 | planned |
| Intel audio `8086:7a50`, **class 04.01** | LAPTOP-VEGA | 6 | **risk:** class 04.01 usually means the audio DSP (cAVS/SOF) is active; whether plain HDA works needs checking |
| RTL8168 `10ec:8168` | LAPTOP-VEGA | 7 | planned (RTL8169/8111 family) |
| RTL8125 `10ec:8125` | DESKTOP-ORION | 7 | not in SPEC list (QUESTIONS.md Q3) |
| RTL8852BE Wi-Fi `10ec:b852` | LAPTOP-VEGA | — | out of scope (no Wi-Fi in SPEC) |
| Framebuffer (GOP) | both | 1 | works (1920×1080×32 on LAPTOP-VEGA) |
