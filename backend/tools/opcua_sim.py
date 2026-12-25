#!/usr/bin/env python3
"""Day 188：本地 OPC-UA 模拟服务（依赖 asyncua）。

启动：
    python3 backend/tools/opcua_sim.py [--port 14840]
默认端点：opc.tcp://127.0.0.1:14840/hede-erp
暴露 5 个测试节点（ns=2）：
    Line1.Temperature (Float)  23.5
    Line1.Pressure    (Double) 1.25
    Line1.Count       (Int32)  4321
    Line1.Running     (Boolean) true
    Line1.Label       (String)  LINE-A
"""
import argparse
import asyncio
import signal

from asyncua import Server, ua


async def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=14840)
    args = parser.parse_args()

    server = Server()
    await server.init()
    server.set_endpoint(f"opc.tcp://{args.host}:{args.port}/hede-erp")
    server.set_server_name("hede-ERP OPC-UA Simulator")
    server.set_security_policy([ua.SecurityPolicyType.NoSecurity])

    idx = await server.register_namespace("urn:hede-erp:sim")
    line = await server.nodes.objects.add_object(idx, "Line1")
    values = [
        ("Temperature", 23.5, ua.VariantType.Float),
        ("Pressure", 1.25, ua.VariantType.Double),
        ("Count", 4321, ua.VariantType.Int32),
        ("Running", True, ua.VariantType.Boolean),
        ("Label", "LINE-A", ua.VariantType.String),
    ]
    nodes = {}
    for name, value, vtype in values:
        var = await line.add_variable_with_id(ua.NodeId(name, idx), ua.QualifiedName(name, idx), ua.Variant(value, vtype))
        nodes[name] = var
        print(f"node {var.nodeid.to_string()} value={value!r}", flush=True)

    stop = asyncio.Event()
    loop = asyncio.get_running_loop()
    for sig in (signal.SIGINT, signal.SIGTERM):
        loop.add_signal_handler(sig, stop.set)

    async with server:
        print(f"OPC-UA simulator listening on opc.tcp://{args.host}:{args.port}/hede-erp", flush=True)
        while not stop.is_set():
            await asyncio.sleep(0.5)


if __name__ == "__main__":
    asyncio.run(main())