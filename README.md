# SigmaOS-firmware-hub

SigmaOS component: **firmware-hub** — firmware blob catalog. Every binary firmware artifact (NIC, GPU, Wi-Fi, DSP firmware; initramfs hooks/modules) is registered with provenance (vendor, version, license, source URL) and a SHA-256 digest verified before staging into an initramfs or /lib/firmware. Registry + verification layer only; loading stays in kernel/drivers.

## Structure

- `src/lib.rs` — library implementation
- `src/main.rs` — CLI entry point
- `docs/` — architecture, principles, testing, security docs

## License

GPL-3.0-or-later
## Documentation

Wiki documentation is available in the SigmaOS Wiki Staging repository:

- [SigmaOS Wiki Staging](https://github.com/AaryanSinghChauhan09/sigmaos-wiki-staging#SigmaOS-firmware-hub) - Full Wiki documentation for all SigmaOS components

## See Also

Related SigmaOS **Package Management** repositories:

- [SigmaOS-build-system](../SigmaOS-build-system/README.md) — SigmaOS package build system
- [SigmaOS-ports](../SigmaOS-ports/README.md) — SigmaOS ports tree
- [SigmaOS-dkms](../SigmaOS-dkms/README.md) — SigmaOS dynamic kernel module support
- [SigmaOS-initramfs](../SigmaOS-initramfs/README.md) — SigmaOS initramfs builder
- [SigmaOS-efi-boot](../SigmaOS-efi-boot/README.md) — SigmaOS EFI boot integration & records
- [SigmaOS-pkg-solver](../SigmaOS-pkg-solver/README.md) — SigmaOS dependency solver
- [SigmaOS-update-system](../SigmaOS-update-system/README.md) — SigmaOS rolling-release update manager
- [SigmaOS-rollback](../SigmaOS-rollback/README.md) — SigmaOS transactional rollback manager
- [SigmaOS-atomic-root](../SigmaOS-atomic-root/README.md) — SigmaOS atomic root updates
- [SigmaOS-recovery-system](../SigmaOS-recovery-system/README.md) — SigmaOS snapshot & recovery utility
