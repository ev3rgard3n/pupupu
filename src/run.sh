#!/bin/bash
set -euo pipefail
exec qemu-system-aarch64 \
    -machine raspi4b -m 2G -smp 4 -accel tcg \
    -kernel /var/tmp/pupupu-rpi4-build/arch/arm64/boot/Image \
    -dtb /var/tmp/pupupu-rpi4/rpi4.dtb \
    -initrd /var/tmp/pupupu-rpi4/initramfs.cpio.gz \
    -append 'console=ttyAMA0 earlycon=pl011,mmio32,0xfe201000 rdinit=/init panic=-1' \
    -nographic -no-reboot -nic none
