#!/usr/bin/env python3
"""轻量 Modbus TCP 从站模拟器（仅标准库），用于 hede_ERP Day188 Modbus 采集联调/自动化测试。

支持功能码：
- 01 读线圈（Coils）
- 02 读离散输入（Discrete Inputs）
- 03 读保持寄存器（Holding Registers）
- 04 读输入寄存器（Input Registers）

默认预置数据（unitId=1）：
- Holding[0] = 215        （S16，scale=0.1 时得到 21.5）
- Holding[1..2] = 3.0f    （F32 ABCD：0x4040 0x0000）
- Holding[3..4] = 100000  （U32 ABCD：0x0001 0x86A0）
- Holding[5] = 12345      （U16）
- Input[0] = 5678         （U16）
- Coil[0] = True
- DiscreteInput[0] = True

用法：
  python3 backend/tools/modbus_sim.py --port 15020
  python3 backend/tools/modbus_sim.py --port 15020 --unit 1 --quiet
"""
import argparse
import socket
import socketserver
import struct
import threading


class ModbusState:
    def __init__(self):
        self.holding = [0] * 256
        self.input_regs = [0] * 256
        self.coils = [False] * 256
        self.discrete = [False] * 256
        self.holding[0] = 215
        self.holding[1], self.holding[2] = struct.unpack(">HH", struct.pack(">f", 3.0))
        self.holding[3], self.holding[4] = struct.unpack(">HH", struct.pack(">I", 100000))
        self.holding[5] = 12345
        self.input_regs[0] = 5678
        self.coils[0] = True
        self.discrete[0] = True
        self.unit_id = 1
        self.lock = threading.Lock()


class ModbusHandler(socketserver.BaseRequestHandler):
    def handle(self):
        state: ModbusState = self.server.state
        self.request.settimeout(10)
        while True:
            try:
                header = self._recv_exact(7)
                if not header:
                    return
                tid, proto, length, unit = struct.unpack(">HHHB", header)
                if proto != 0 or length < 2 or length > 254:
                    return
                pdu = self._recv_exact(length - 1)
                if not pdu:
                    return
                func = pdu[0]
                if unit != state.unit_id and state.unit_id != 0:
                    self._send_exception(tid, func, 11)  # gateway target device failed
                    continue
                if func in (1, 2, 3, 4) and len(pdu) >= 5:
                    addr, qty = struct.unpack(">HH", pdu[1:5])
                    with state.lock:
                        if func == 1:
                            payload = self._pack_bits(state.coils, addr, qty)
                        elif func == 2:
                            payload = self._pack_bits(state.discrete, addr, qty)
                        elif func == 3:
                            payload = self._pack_regs(state.holding, addr, qty)
                        else:
                            payload = self._pack_regs(state.input_regs, addr, qty)
                    if payload is None:
                        self._send_exception(tid, func, 2)  # illegal data address
                    else:
                        self._send_response(tid, unit, bytes([func, len(payload)]) + payload)
                else:
                    self._send_exception(tid, func, 1)  # illegal function
            except (socket.timeout, ConnectionError, OSError):
                return

    def _recv_exact(self, n):
        buf = b""
        while len(buf) < n:
            chunk = self.request.recv(n - len(buf))
            if not chunk:
                return b""
            buf += chunk
        return buf

    def _send_exception(self, tid, func, code):
        self._send_response(tid, self.server.state.unit_id, bytes([func | 0x80, code]))

    def _send_response(self, tid, unit, pdu):
        frame = struct.pack(">HHHB", tid & 0xFFFF, 0, len(pdu) + 1, unit) + pdu
        self.request.sendall(frame)

    @staticmethod
    def _pack_regs(regs, addr, qty):
        if qty < 1 or qty > 125 or addr + qty > len(regs):
            return None
        return struct.pack(">" + "H" * qty, *regs[addr:addr + qty])

    @staticmethod
    def _pack_bits(bits, addr, qty):
        if qty < 1 or qty > 2000 or addr + qty > len(bits):
            return None
        byte_count = (qty + 7) // 8
        out = bytearray(byte_count)
        for i in range(qty):
            if bits[addr + i]:
                out[i // 8] |= 1 << (i % 8)
        return bytes(out)


class ModbusServer(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True

    def __init__(self, addr, state):
        super().__init__(addr, ModbusHandler)
        self.state = state


def start_server(host="127.0.0.1", port=15020, unit_id=1):
    state = ModbusState()
    state.unit_id = unit_id
    server = ModbusServer((host, port), state)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    return server, state


def main():
    parser = argparse.ArgumentParser(description="hede_ERP Modbus TCP 模拟器")
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=15020)
    parser.add_argument("--unit", type=int, default=1)
    parser.add_argument("--quiet", action="store_true")
    args = parser.parse_args()
    server, _ = start_server(args.host, args.port, args.unit)
    if not args.quiet:
        print(f"Modbus TCP simulator listening on {args.host}:{args.port} unit={args.unit}", flush=True)
    try:
        while True:
            threading.Event().wait(3600)
    except KeyboardInterrupt:
        server.shutdown()


if __name__ == "__main__":
    main()