# Сервер STUN для tools/nat.sh: отвечает, с какого адреса пришёл вопрос.
import socket, struct, sys
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); s.bind((sys.argv[1], 3478))
while True:
    d, (ip, port) = s.recvfrom(999)
    a = bytes(x ^ y for x, y in zip(socket.inet_aton(ip), b'\x21\x12\xa4\x42'))
    s.sendto(b'\x01\x01\x00\x0c' + d[4:20] + struct.pack('>HHBBH', 0x20, 8, 0, 1, port ^ 0x2112) + a, (ip, port))
