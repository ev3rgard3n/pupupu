#!/bin/bash
set -euo pipefail
HERE=$(cd -- "$(dirname -- "$0")" && pwd)
LAB=/var/tmp/pupupu-rpi4
BUILD=/var/tmp/pupupu-rpi4-build
SOURCE="$LAB/linux-source-7.3"
export LIBCLANG_PATH=/usr/lib/llvm-19/lib
export RUST_LIB_SRC=/usr/src/rustc-$(rustc --version | cut -d' ' -f2)/library
mkdir -p "$LAB" "$BUILD"
if [ ! -f "$SOURCE/Makefile" ]; then
    tar -xf /usr/src/linux-source-7.3.tar.xz -C "$LAB"
fi
if [ ! -f "$LAB/busybox-arm64/usr/bin/busybox" ]; then
    wget -q -O "$LAB/busybox-arm64.deb" https://deb.debian.org/debian/pool/main/b/busybox/busybox-static_1.37.0-6+b9_arm64.deb
    dpkg-deb -x "$LAB/busybox-arm64.deb" "$LAB/busybox-arm64"
fi
if [ ! -f "$BUILD/.config" ]; then
    make -C "$SOURCE" O="$BUILD" ARCH=arm64 LLVM=-19 tinyconfig
    "$SOURCE/scripts/config" --file "$BUILD/.config" \
        --enable PRINTK --enable TTY --enable SERIAL_AMBA_PL011 \
        --enable SERIAL_AMBA_PL011_CONSOLE --enable BINFMT_ELF \
        --enable BINFMT_SCRIPT --enable BLK_DEV_INITRD --enable RD_GZIP \
        --enable MODULES --enable MODULE_UNLOAD --enable RUST \
        --enable PROC_FS --enable SYSFS --enable DEVTMPFS \
        --enable FUTEX --enable MULTIUSER --enable TMPFS \
        --enable DMA_CMA --enable CMA --enable DMA_API_DEBUG \
        --enable ARM_GIC --enable ARM_ARCH_TIMER --enable OF \
        --disable PINCTRL_BCM2835 --disable DMA_BCM2835 \
        --disable WERROR --set-val NR_CPUS 4
    make -C "$SOURCE" O="$BUILD" ARCH=arm64 LLVM=-19 olddefconfig
fi
grep -q '^CONFIG_RUST=y' "$BUILD/.config"
make -C "$SOURCE" O="$BUILD" ARCH=arm64 LLVM=-19 -j8 Image modules
mkdir -p "$LAB/module"
cp "$HERE/main.rs" "$LAB/module/main.rs"
cp "$HERE/Makefile" "$LAB/module/Makefile"
make -C "$SOURCE" O="$BUILD" ARCH=arm64 LLVM=-19 M="$LAB/module" modules
dtc -I dts -O dtb -o "$LAB/rpi4.dtb" "$HERE/rpi4.dts"
ROOT="$LAB/rootfs"
mkdir -p "$ROOT"/{bin,dev,proc,sys,tmp}
cp "$LAB/busybox-arm64/usr/bin/busybox" "$ROOT/bin/busybox"
for app in sh mount insmod rmmod dmesg uname poweroff cat ls grep; do
    ln -sf busybox "$ROOT/bin/$app"
done
cp "$LAB/module/main.ko" "$ROOT/"
cat > "$ROOT/init" <<'INIT'
#!/bin/sh
export PATH=/bin
mount -t devtmpfs devtmpfs /dev
exec </dev/console >/dev/console 2>&1
mount -t proc proc /proc
mount -t sysfs sysfs /sys
uname -a
insmod /main.ko
if dmesg | grep -q RPI4_GPIO_DMA_OK; then
    echo SELFTEST_OK
else
    echo SELFTEST_FAILED
fi
echo 'Repeat: rmmod main; insmod /main.ko'
exec sh
INIT
chmod +x "$ROOT/init"
(cd "$ROOT" && find . -print0 | cpio --null -o --format=newc 2>/dev/null | gzip -1) > "$LAB/initramfs.cpio.gz"
echo "Built $LAB/module/main.ko"
