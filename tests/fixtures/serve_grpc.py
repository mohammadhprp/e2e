"""Run a local, reflection-enabled unary gRPC fixture on the requested port."""
import sys
from concurrent import futures

import grpc
from grpc_health.v1 import health, health_pb2, health_pb2_grpc
from grpc_reflection.v1alpha import reflection

server = grpc.server(futures.ThreadPoolExecutor(max_workers=2))
service = health.HealthServicer()
service.set("", health_pb2.HealthCheckResponse.SERVING)
health_pb2_grpc.add_HealthServicer_to_server(service, server)
reflection.enable_server_reflection(("grpc.health.v1.Health", reflection.SERVICE_NAME), server)
if not server.add_insecure_port(f"127.0.0.1:{int(sys.argv[1])}"):
    raise RuntimeError("could not bind gRPC fixture")
server.start()
server.wait_for_termination()
