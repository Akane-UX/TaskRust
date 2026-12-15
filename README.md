# TaskRust-X01 (`TaskRust`)

Task Manager & System Monitor GUI native **Rust** berbasis **GPUI** (`gpui-kit`, Wayland + Vulkan) dengan kepadatan informasi ala `btop`, ultra-ringan, interaktif, dan terintegrasi dengan **Arch Linux + Hyprland + Serpantinum**.

## Fitur Utama
- **Overview Dashboard ala `btop`**: Grafik area/waveform GPU-accelerated untuk CPU (total + per-core bars + frekuensi + suhu + load avg), Memory/Swap/ZRAM, GPU summary, Disk I/O, Network throughput, dan Top Processes.
- **Process Manager Lanjut & Inspector Drawer**: Virtualized table (`uniform_list`), live search (`/`), **Flat ↔ Tree View (`t`)**, multi-column sorting, `SIGTERM`, `SIGKILL`, `SIGSTOP` (Pause), `SIGCONT` (Resume), **Renice (`-20..19`)**, **CPU Affinity** per-core, serta panel Inspector (Open Files `/proc/<pid>/fd`, Active Ports/Sockets, Cmdline, Environment Variables). Eskalasi root otomatis via `pkexec` hanya saat dibutuhkan.
- **GPU & Hardware Sensors**: Monitor NVIDIA (dynamic `libnvidia-ml.so.1` NVML tanpa subprocess: Util, VRAM, Temp, Power, Clock, Fan, P-State), Intel iGPU (`/sys/class/drm`), serta sensor suhu/kipas/daya `hwmon`.
- **Disk I/O & Active Network Sockets**: Grafik Read/Write per-device, kapasitas partisi, interface jaringan, dan tabel koneksi TCP/UDP aktif (`All`, `LISTEN`, `TCP`, `UDP`) terpetakan ke PID & proses pemiliknya.
- **Manajemen Service `systemd`**: Daftar unit **System** & **User** (`--user`), filter status, aksi `Start`/`Stop`/`Restart`/`Reload`/`Enable`/`Disable` (`pkexec` untuk unit sistem), dan viewer 80 baris log terakhir `journalctl`.
- **Live-Sync Tema Serpantinum**: Memantau `~/.config/serpantinum/settings.json` secara real-time + 3 preset bawaan (`Catppuccin Mocha`, `Tokyo Night`, `Gruvbox Dark`).

## Shortcut Keyboard
| Tombol | Fungsi |
| :--- | :--- |
| `1` – `6` | Pindah tab (`Overview`, `Processes`, `GPU & Sensors`, `Disk`, `Network`, `Systemd`) |
| `/` | Fokus pencarian / filter proses |
| `t` | Toggle **Flat ↔ Tree View** |
| `Space` | Pause / Resume sampling |
| `+` / `=` | Siklus interval refresh (`250ms` / `500ms` / `1000ms` / `2000ms`) |
| `j` / `k` atau `↑` / `↓` | Navigasi baris proses |
| `Enter` | Buka **Process Inspector Drawer** |
| `Esc` | Tutup Inspector / hapus filter |

## Build & Instalasi (Arch Linux)
```bash
cargo build --release
./scripts/install-arch.sh
taskrust
```
