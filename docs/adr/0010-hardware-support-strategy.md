# ADR 0010: Hardware support strategy: "runs on every Intel/AMD PC"

Status: accepted, 2026-11-30 (owner decisions after the LAPTOP-VEGA boot). Refines SPEC §2 and §5.

## Goal (owner)

VICEBOOT must run on every kind of machine with an Intel or AMD x86-64 processor: hardware layers
such as graphics and networking included.

## How each layer gets there

| Layer | How it covers "every PC" | Status |
|---|---|---|
| CPU, SMP, APIC, timers, ACPI, PCI | vendor-neutral standards; Intel and AMD handled by the same code; CPU features probed, never assumed (e.g. TSC trusted only when proven, ADR 0009) | done (Phase 2); AMD CPU model tested in QEMU |
| **Graphics** | **firmware framebuffer only** (UEFI GOP / VBE): every GPU vendor (Intel, AMD, NVIDIA) provides it. No native GPU drivers (owner decision). | done (Phase 1); verified on LAPTOP-VEGA (Intel UHD + RTX 5070) |
| USB, SATA, NVMe, HD Audio | standardized controller interfaces (xHCI, AHCI, NVMe, HDA): one driver each serves all vendors | Phases 3, 4b, 6 |
| Input, USB storage, USB audio, USB network | USB device classes (HID, MSC, UAC, CDC-ECM/NCM): vendor-independent | Phases 3, 4b, 6, 7 |
| **Ethernet** | per chip family. **In Step 1** (owner decision): virtio-net; Intel e1000 / e1000e / igb (I210/I211) / igc (I225/I226); Realtek RTL8139, RTL8111/8168/8169 (r8169 family), **RTL8125 / RTL8126** (2.5/5 GbE). **Plus USB Ethernet as the universal fallback:** CDC-ECM, CDC-NCM, and the two most common adapter chips without class support, Realtek RTL8152/8153 and ASIX AX88179. Any PC with a USB port gets network that way. | Phase 7 |
| **Wi-Fi** | per chip, with vendor firmware and an 802.11 + WPA2/3 stack | **after Step 1** (owner decision): evaluated in its own ADR |
| **Laptop audio DSPs** (Intel SOF + SoundWire, AMD ACP) | per vendor, with DSP firmware and codec drivers | **after Step 1** (owner decision). Until then: HDMI/HDA where present, **USB Audio Class** as the universal fallback (any USB headset/DAC). |

Unsupported hardware never stops the boot (SPEC §2.3): the C64 always starts. Missing drivers show up
in the System-info screen (Phase 10) and in `docs/hardware-compat.md`.

## Changes to the SPEC plan

- Phase 6 (audio): USB Audio Class moves from "later" into Step 1. It is the only sound path on laptops
  like LAPTOP-VEGA (no Intel HDA codec; speakers behind the DSP). **Corrected by ADR 0024 (2026-12-03):** LAPTOP-VEGA has a Realtek ALC257 HDA codec on the DSP's HDA link; the HDA driver now drives Intel DSP-class devices as plain HDA.
- Phase 7 (network): Intel igb/igc and Realtek RTL8125/8126 become Step 1 drivers (SPEC listed I21x/I22x
  as "ADR on scope", RTL8125 was QUESTIONS.md Q3). USB Ethernet (CDC-ECM/NCM, RTL8152/8153, AX88179)
  is no longer optional.
- Testing: QEMU covers virtio/e1000/e1000e/igb/rtl8139 and AMD CPU models; the other chips need real
  hardware (owner's PCs: RTL8168 on LAPTOP-VEGA, RTL8125 on DESKTOP-ORION).

## Rejected

- Native GPU drivers: years of work per vendor, NVIDIA's documentation isn't public, and no benefit for
  a 384×272 picture.
- "Every NIC ever": each driver needs real hardware to verify. Coverage grows from the owner's machines
  and reports; USB Ethernet closes the gap meanwhile.
