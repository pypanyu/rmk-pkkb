# firmware/

固件二进制不进 git（每次构建都不一样，仓库里存二进制约 2 MB/次）。

下载地址（三种任选）：

1. **Releases**（推荐，稳定直链）
   - 每次带 `[release]` 的提交、`v*` tag、或手动触发 Actions 都会新建一个 release，
     里面是 `rmk-central.uf2` / `rmk-peripheral.uf2` / `rmk-peripheral2.uf2` 与对应 `.hex`。
   - 例：<https://github.com/pypanyu/rmk-pkkb/releases>
2. **Actions 产物**
   - 最新一次 `Build Toykit v2 dongle firmware` 的 Artifacts 里 `toykit-dongle-firmware`。
3. **本地构建**
   ```shell
   cargo build --release
   cargo make uf2 --release   # 或按 Makefile.toml 里的 objcopy + hex-to-uf2
   ```

## 烧录

- dongle：`rmk-central.uf2` 拖进 bootloader 盘（nice!nano 等 Adafruit/nRF52 UF2 bootloader）。
- 左半体：`rmk-peripheral.uf2`；右半体：`rmk-peripheral2.uf2`。
- 三块板子必须来自同一次构建，否则 split 协议/配置可能不匹配。

刷完 dongle 后：拔掉 USB 再插上，等两个半体自动连上（屏上第一行会从 `USB` 变 `BLE0`）。
电量行要等半体上报（每 30 s 一次）才有数字，之前显示 `--`。
