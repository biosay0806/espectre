# -*- coding: utf-8 -*-
"""
ESPectre 板子换热点用的配网脚本（单文件，不依赖 ESPectre 源码和 venv）

用法：
    pip install pyserial
    python 配网.py                      # 自动找串口，交互输入 SSID / 密码
    python 配网.py COM7                 # 指定串口
    python 配网.py COM7 MyHotspot 12345678

板子必须插 USB-Serial-JTAG 口（板上第二个 Type-C），
设备管理器里出现的是「USB JTAG/serial debug unit」，不是 CH340 那个口。
"""
import sys
import time

try:
    import serial
    from serial.tools import list_ports
except ImportError:
    print("缺少 pyserial，请先执行：pip install pyserial")
    sys.exit(1)

# ---- Improv Serial 协议常量 ----
HEADER = b"IMPROV"
VERSION = 1
PKT_CURRENT_STATE = 0x01
PKT_ERROR = 0x02
PKT_RPC = 0x03
PKT_RPC_RESPONSE = 0x04

CMD_WIFI_SETTINGS = 0x01
CMD_GET_CURRENT_STATE = 0x02
CMD_GET_DEVICE_INFO = 0x03

STATE_NAMES = {
    0x00: "STOPPED",
    0x01: "AWAITING_AUTHORIZATION",
    0x02: "AUTHORIZED",
    0x03: "PROVISIONING",
    0x04: "PROVISIONED",
}


def encode_frame(pkt_type, data=b""):
    if len(data) > 0xFF:
        raise ValueError("帧数据超过 255 字节")
    frame = bytearray(HEADER)
    frame.append(VERSION)
    frame.append(pkt_type)
    frame.append(len(data))
    frame.extend(data)
    frame.append(sum(frame) & 0xFF)
    frame.append(0x0A)  # LF，收尾用
    return bytes(frame)


def encode_rpc(command, values=()):
    enc = [v.encode("utf-8") for v in values]
    for v in enc:
        if len(v) > 0xFF:
            raise ValueError("字符串超过 255 字节")
    payload = bytearray((command, sum(len(v) + 1 for v in enc)))
    for v in enc:
        payload.append(len(v))
        payload.extend(v)
    return encode_frame(PKT_RPC, bytes(payload))


class Parser:
    """Improv 帧布局：IMPROV(6) 版本(1) 类型(1) 长度(1) 数据(len) 校验和(1) LF(1)"""

    def __init__(self):
        self.buf = bytearray()

    def feed(self, chunk):
        self.buf.extend(chunk)
        out = []
        while True:
            i = self.buf.find(HEADER)
            if i < 0:
                # 丢掉不可能构成帧头的尾巴
                if len(self.buf) > len(HEADER) - 1:
                    del self.buf[: len(self.buf) - (len(HEADER) - 1)]
                break
            if i > 0:
                del self.buf[:i]
            if len(self.buf) < 10:
                break
            length = self.buf[8]
            total = 10 + length  # 9 字节头 + 数据 + 校验和 + LF
            if len(self.buf) < total:
                break
            frame = bytes(self.buf[:total])
            del self.buf[:total]
            # 校验和覆盖帧头和数据，不含校验和本身与 LF
            if (sum(frame[: 9 + length]) & 0xFF) != frame[9 + length]:
                continue
            out.append((frame[7], frame[9 : 9 + length]))
        return out


def parse_rpc_response(data):
    if len(data) < 2:
        return None, ()
    declared = data[1]
    actual = len(data) - 2
    if declared + 1 == actual and data[-1] == 0:
        data = data[:-1]  # 兼容 SDK 1.2.x 保留的内部校验字节
    elif declared != actual:
        return None, ()
    vals = []
    off = 2
    while off < len(data):
        n = data[off]
        off += 1
        end = off + n
        if end > len(data):
            break
        vals.append(data[off:end].decode("utf-8", "replace"))
        off = end
    return data[0], tuple(vals)


def find_port():
    ports = list(list_ports.comports())
    # 优先挑 JTAG 口
    for p in ports:
        d = (p.description or "") + " " + (p.manufacturer or "")
        if "JTAG" in d.upper():
            return p.device
    for p in ports:
        if "CH340" not in (p.description or "").upper():
            return p.device
    return ports[0].device if ports else None


def read_frames(ser, parser, deadline):
    frames = []
    while time.monotonic() < deadline:
        chunk = ser.read(256)
        if chunk:
            frames.extend(parser.feed(chunk))
        elif frames:
            break
    return frames


def main():
    args = [a for a in sys.argv[1:]]
    port = None
    if args and args[0].upper().startswith("COM"):
        port = args.pop(0)
    ssid = args.pop(0) if args else None
    password = args.pop(0) if args else None

    if not port:
        port = find_port()
    if not port:
        print("没找到串口。请确认：")
        print("  1) 数据线插的是 USB-Serial-JTAG 口（板上第二个 Type-C）")
        print("  2) 设备管理器里能看到「USB JTAG/serial debug unit」")
        sys.exit(1)
    print("串口:", port)

    if not ssid:
        ssid = input("热点名称 SSID: ").strip()
    if password is None:
        password = input("热点密码（无密码直接回车）: ").strip()
    if not ssid:
        print("SSID 不能为空")
        sys.exit(1)

    try:
        ser = serial.Serial(port, 115200, timeout=0.2)
    except Exception as e:
        print("打开串口失败:", e)
        print("串口可能被别的程序占用（比如串口助手、另一个终端）。")
        sys.exit(1)

    parser = Parser()
    try:
        ser.reset_input_buffer()

        # 1) 唤醒并确认设备在听
        print("正在连接板子…")
        ok = False
        end = time.monotonic() + 25
        while time.monotonic() < end and not ok:
            ser.write(encode_rpc(CMD_GET_CURRENT_STATE))
            for ptype, data in read_frames(ser, parser, time.monotonic() + 2.0):
                if ptype == PKT_CURRENT_STATE and len(data) == 1:
                    ok = True
                    print("  当前状态:", STATE_NAMES.get(data[0], hex(data[0])))
            if not ok:
                time.sleep(0.4)
        if not ok:
            print("板子没响应。请检查：插的是不是 JTAG 口 / 有没有插反 / 固件是否还在。")
            sys.exit(1)

        # 2) 下发凭据
        print("正在写入 WiFi 凭据: %s" % ssid)
        ser.write(encode_rpc(CMD_WIFI_SETTINGS, [ssid, password]))

        provisioned = False
        endpoint = None
        end = time.monotonic() + 90
        while time.monotonic() < end:
            for ptype, data in read_frames(ser, parser, time.monotonic() + 1.5):
                if ptype == PKT_CURRENT_STATE and len(data) == 1:
                    name = STATE_NAMES.get(data[0], hex(data[0]))
                    print("  状态:", name)
                    if data[0] == 0x04:
                        provisioned = True
                elif ptype == PKT_ERROR:
                    print("  设备报错:", data.decode("utf-8", "replace") or "未知错误")
                elif ptype == PKT_RPC_RESPONSE:
                    _, vals = parse_rpc_response(data)
                    for v in vals:
                        if v.startswith("http"):
                            endpoint = v
            if provisioned and endpoint:
                break
            if provisioned and not endpoint:
                # 已经连上了，再问一次设备信息拿地址
                ser.write(encode_rpc(CMD_GET_DEVICE_INFO))
                time.sleep(1.0)
                for ptype, data in read_frames(ser, parser, time.monotonic() + 2.0):
                    if ptype == PKT_RPC_RESPONSE:
                        _, vals = parse_rpc_response(data)
                        for v in vals:
                            if v.startswith("http"):
                                endpoint = v
                if endpoint:
                    break
                if time.monotonic() > end - 60:
                    break
            time.sleep(0.5)

        if not provisioned:
            print("配网失败。常见原因：")
            print("  1) 热点是 5GHz —— ESP32-S3 只有 2.4G 射频，必须切成 2.4G")
            print("  2) 密码输错了")
            print("  3) 热点没开，或者开了「AP 隔离 / 访客模式」")
            sys.exit(1)

        print()
        print("配网成功")
        if endpoint:
            print("板子地址:", endpoint)
        print("接下来：电脑连同一个热点，打开控制台点「扫描设备」。")
    finally:
        ser.close()


if __name__ == "__main__":
    main()
