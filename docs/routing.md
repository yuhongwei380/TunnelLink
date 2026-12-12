# 分流与发行版本

## 本地打包预配

以普通员工版为例。目标是让指定的企业域名在中国大陆和海外都走企业网关，其他域名按员工所在地区分流。以下操作在仓库根目录执行，使用 Node.js 22 或更新版本，无需 GitHub Secrets。请先按[内置配置加密](building.md#内置配置加密)设置本地环境变量 `CONFIG_ENCRYPTION_KEY`。

1. 创建 `custom-config/profiles/enterprise/`，将完整的企业连接配置放在该目录，命名为 `client.ovpn`。证书等外部文件的处理见[自定义构建配置](../custom-config/README.md)。
2. 在同一目录新建 `routing-policy.json`，以 UTF-8 无 BOM 保存以下 JSON。示例使用保留域名，打包前请替换为企业实际域名。每个数组元素是一条规则，不要写协议、路径、通配符或行尾反斜杠。

```json
{
  "mode": "smart",
  "location": "china",
  "forceVpn": ["DOMAIN-SUFFIX,corp.example.com", "DOMAIN-SUFFIX,office.example.org"],
  "forceDirect": [],
  "vpnDns": []
}
```

`forceVpn` 中的后缀覆盖根域名及所有子域名，优先于内置的国内域名规则。`forceDirect` 留空表示没有额外的直连规则。`vpnDns` 留空时使用 OpenVPN 引擎从连接配置和服务端下发参数中取得的 DNS。强制域名需要可用的企业网关 DNS，若两处都没有提供，请在 `vpnDns` 中填写实际可用的服务器 IP。

`location: "china"` 将中国大陆设为默认地区，无需公网 IP 查询服务。海外员工需在断开时切换为“海外及其他地区”，也可在构建时改为 `"overseas"`。需要自动识别时，请同时设置 `"auto"` 和有效的 `regionUrl`，详见[网络环境](#网络环境)。

3. 先执行以下命令准备隔离源码。此步骤不编译、不连接网关。下面以 Windows 为例，在同一终端验证加密包。Mac 上将路径中的 `windows` 换成 `macos`。验证通过时应列出 `builtin` 和 `routing` 两段。

```sh
node build.mjs --edition employee --prepare-only
node make/config-crypto.mjs verify .cache/work/windows/employee/source/resources/settings/builtin.enc
```

4. 确认后执行正式打包命令，从 `build_dist/<平台>/employee/` 取安装包。修改预置文件后需重新打包并更新客户端，已安装的客户端不会读取本地构建目录。

```sh
node build.mjs --edition employee
```

**规则只绑定对应的内置配置。** 用户手动导入的配置即使与内置配置同名，也不会继承这些规则。单独执行 `node build.mjs` 不读取上述两个文件。内置配置与规则已加密，但客户端可自动解密，请限制源码缓存和安装包的访问范围，不要公开提交或分发含私有资料的文件。

## 选择发行版

在项目根目录执行构建。原有 `node build.mjs` 继续使用 `custom-config/client.ovpn` 和已有功能开关。使用 `--edition` 时，内置配置与导入权限由发行版决定，不能同时传入其他配置覆盖选项。

| 命令                                 | 内置配置                           | 分流设置                                                           |
| ------------------------------------ | ---------------------------------- | ------------------------------------------------------------------ |
| `node build.mjs --edition employee`  | Enterprise Gateway                 | 管理员预设策略，员工可在智能模式下指定地区                         |
| `node build.mjs --edition demo`      | Demo Gateway                       | 遵循原始配置，无导入、管理、分流入口，不打包企业配置和国内规则数据 |
| `node build.mjs --edition developer` | Enterprise Gateway 和 Demo Gateway | 支持添加配置、独立编辑和切换。保留管理员强制走企业网关的规则       |
| `node build.mjs --edition all`       | 分别生成上述三个版本               | 每个版本有独立的构建源目录与产物目录                               |

准备私有文件时沿用[自定义配置要求](../custom-config/README.md)，将证书和密钥内嵌到 OVPN。不需要在源码中填写企业 DNS。

```text
custom-config/profiles/
├── enterprise/
│   ├── client.ovpn
│   └── routing-policy.json
└── demo/
    ├── client.ovpn
    └── routing-policy.json
```

- `employee` 只需 `enterprise/client.ovpn`。省略企业策略时默认使用智能分流，未提供地区查询地址时需手动选择地区。员工只能调整智能模式下的网络环境。
- `demo` 只需 `demo/client.ovpn`，始终按原始配置连接，忽略两个策略文件。
- `developer` 和 `all` 需要两份内容不同的 `client.ovpn`。研发版分别读取两个目录中的可选策略。企业配置默认为智能分流，Demo 配置默认为原始模式。若给 Demo 单独预置分流规则，还需明确选择支持这些规则的模式。研发人员可以追加规则，保存时仍会保留管理员预置的 `forceVpn`。
- 研发版可用 `node build.mjs --edition developer --prepare-only` 预检，再对相应的 `developer/source/resources/settings/builtin.enc` 执行 `verify`。应显示 `builtin`、`routing`、`demo` 三段。需要核对具体规则时，按[管理员离线排查](building.md#内置配置加密)解密并查看 `routing.policies.builtin` 和 `routing.policies.demo`。隔离目录的 `routing.json` 只保留空策略占位。

`--prepare-only` 只准备源码，无需连接企业网关。准备结果保存在 `.cache/work/<平台>/<版本>/source`，安装包在 `build_dist/<平台>/<版本>/`。这些目录包含私有资料，应限制访问。三个版本共用应用标识，适合分别分发给不同人员。实际访问权限仍由服务端控制。

## 为企业配置规则

以下示例对企业域名、单个业务域名和内网网段强制走企业网关。请替换示例域名、网段和地区查询地址。填写域名时使用 ASCII 或 Punycode。

```json
{
  "mode": "smart",
  "location": "auto",
  "regionUrl": "https://ip.example.com/address",
  "vpnDns": [],
  "forceVpn": [
    "DOMAIN-SUFFIX,company.example",
    "DOMAIN,partner.example.org",
    "IP-CIDR,192.168.7.0/24"
  ],
  "forceDirect": ["DOMAIN,local.example.org"]
}
```

- `DOMAIN` 只匹配完整名称，`DOMAIN-SUFFIX` 包含根域名和所有子域名。IP 规则使用规范的 IPv4 或 IPv6 网络前缀。强制走企业网关的网段不能与直连网段重叠。最多 512 条规则、32 KiB 策略。
- `vpnDns` 留空时使用引擎报告的 DNS，手动覆盖时最多填写 8 个 IP 地址。企业网关 DNS 缺失时不会向本地或公共 DNS 转发企业查询。需要企业解析时连接会提示补充配置。无域名规则的仅网段模式可只用本地 DNS。
- 策略按配置 ID、配置内容摘要、发行版和管理员默认策略隔离。重命名保留规则，删除导入配置时移除关联策略，替换内容后重新采用默认值。连接期间只读。
- 规则预览只使用本地规则计算预期出口。实际出口还取决于服务端下发的网段、搜索域、解析结果和已有路由。

### 网络环境

`smart` 模式下，`location` 可填 `china`、`overseas` 或 `auto`。选择手动地区时不会查询外部服务。自动模式只在连接前访问配置的 `regionUrl`，要求 HTTPS GET 返回纯文本公网 IPv4 或 IPv6 地址，最多 128 字节，超时 4 秒，不跟随重定向。服务端能看到请求来源 IP。客户端使用内置网段库离线分类，不向该服务发送访问的域名。

未设置地址时，选择“中国大陆”或“海外及其他地区”后保存。旧配置缺少地址时，点击连接会先打开分流设置。查询失败时停止连接并提示手动选择地区，避免意外使用原始 OVPN 的默认路由。无外部查询条件的企业可直接预设地区。更换网络后断开并重新连接，以重新读取地区、本地网关和 DNS。

| 模式           | DNS 与流量策略                                                                     |
| -------------- | ---------------------------------------------------------------------------------- |
| `original`     | 由 OpenVPN 处理原始配置。不会启动本地 DNS 服务                                     |
| `smart`        | 中国大陆使用国内直连，其他地区使用仅企业资源                                       |
| `china-direct` | 默认走企业网关，国内域名和国内地址直连，企业规则优先                               |
| `include-only` | 默认本地，企业域名、指定网段和原有企业网关路由走隧道                               |
| `global`       | 默认走企业网关，使用企业网关 DNS，忽略自定义直连规则。保留必要的网络和原始显式路由 |

## DNS 与路由的生命周期

分流模式下，收到连接事件后，客户端最多等待 8 秒，确认隧道地址可用、企业网关 DNS 走隧道、本地 DNS 走本地出口（全局模式不使用本地 DNS）。等待期间不转发 DNS 请求。超时会停止连接，清理本次创建的路由。Windows 的 DNS 出口冲突提示按“当前网卡编号 → 预期网卡编号”显示，横线表示未查到可用路由。

分流启用时，后台先记录本地出口和 DNS，并绑定回环地址 `127.0.0.1:53` 的 UDP 和 TCP 端口。Windows 上如遇占用或权限冲突，会依次尝试 `127.0.0.2` 至 `127.0.0.4`，仅使用两个协议都可监听的地址。OpenVPN 在过滤和合并选项后报告 DNS、隧道地址和企业网关网段，使用自身的平台配置器设置和还原回环解析器。若所有候选地址的 53 端口均无法绑定、DNS 地址冲突、必需的地址不可用，或配置要求阻断外部 DNS、强制加密 DNS、强制 DNSSEC 等不兼容策略，分流连接会提示错误。此时可使用原始模式。

DNS 服务在返回结果前为相关的 A、AAAA 和 CNAME 目标检查出口并按需设置主机路由。网段规则和上游 DNS 在会话内保留，动态路由随 TTL 到期。国内 IP 网段分批安装，刚连接时直接访问 IP 可能暂时使用默认出口。相同 IP 出口冲突时优先保留企业网关。重连或断开时移除本次会话创建的路由。Windows 路由使用有限有效期并在会话中续期。

企业服务端需要允许访问对应资源。基于系统 DNS 和 IP 路由的方案无法对共享 IP 上的所有域名分别强制出口。应用自带 DoH、缓存结果、直接连接 IP、已建立的连接及未被隧道覆盖的地址族也可能不遵循域名策略。此功能不提供断线阻断。需要严格访问控制的环境应配合服务端限制及受管终端策略。

## 离线规则库

[国内域名](https://github.com/v2fly/domain-list-community)使用 cn 分类，包含完整匹配、后缀及正则规则。[国内 IP](https://github.com/gaoyifan/china-operator-ip)使用 BGP 分类的 IPv4 和 IPv6 列表。许可声明位于 `LICENSES/routing`。内置快照位于 `resources/routing/cn.json`，包含来源、校验和和 IP 数据提交号。

构建默认读取仓库快照，可显式使用 `--offline-rules`。这项参数只控制规则数据，首次构建的工具链和其他依赖仍需事先准备。维护者可在具备网络访问的构建机运行 `node make/update-routing-rules.mjs` 或在构建时传 `--update-rules`。脚本校验域名库 SHA-256、检查列表结构和网段格式，再整体替换快照。更新失败保留旧文件。发布前应检查数据差异及上游许可。客户端本身不自动下载规则。
