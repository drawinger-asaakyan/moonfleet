#!/bin/bash
# Игра через интернет на настоящих роутерах ядра Linux, без прав администратора и без выхода наружу:
# два дома, два роутера, между ними «интернет» с двумя серверами STUN. Около 15 с.
# Должно быть: plain и one_home играют, strict и both_strict узнают о строгом роутере и не встречаются.
# Из Windows: wsl -d Ubuntu -- bash -l ./tools/nat.sh
cd "$(dirname "$0")/.." || exit 1
if [ -z "$INSIDE" ]; then
    export CARGO_TARGET_DIR=~/.cache/moonfleet-target CARGO_TERM_COLOR=never
    cargo build --example meet 2>&1 | grep -A9 -E '^(error|warning)'
    export INSIDE=1 MEET=$CARGO_TARGET_DIR/debug/examples/meet
    for case in plain strict both_strict one_home; do
        timeout -k 2 30 unshare -rnm --kill-child --fork --pid bash "$0" $case &
    done
    wait; exit
fi
mount -t tmpfs t /run; mkdir /run/netns; D=$(mktemp -d)
for n in net ra rb a b c; do ip netns add $n; ip -n $n link set lo up; done
link() { # пространство, имя, адрес, мост
    ip link add name "$1-$2" netns "$1" type veth peer name "p-$1-$2" netns "$4"
    ip -n "$1" addr add "$3" dev "$1-$2"; ip -n "$1" link set dev "$1-$2" up
    ip -n "$4" link set dev "p-$1-$2" master sw up
}
for n in net ra rb; do ip -n $n link add name sw type bridge; ip -n $n link set sw up; done
for i in 1 2; do ip -n net addr add 203.0.113.$i/24 dev sw; done
link ra w 203.0.113.10/24 net; link rb w 203.0.113.20/24 net
ip -n ra addr add 192.168.1.1/24 dev sw; ip -n rb addr add 192.168.2.1/24 dev sw
link a l 192.168.1.5/24 ra; link c l 192.168.1.6/24 ra; link b l 192.168.2.5/24 rb
for n in a c; do ip -n $n route add default via 192.168.1.1; done; ip -n b route add default via 192.168.2.1
router() { # роутер, порт наружу: свой для каждого собеседника или нет
    ip netns exec "$1" sysctl -qw net.ipv4.ip_forward=1
    ip netns exec "$1" iptables -t nat -A POSTROUTING -o "$1-w" -j MASQUERADE $2
    ip netns exec "$1" iptables -A INPUT -i "$1-w" -j DROP
    ip netns exec "$1" iptables -A FORWARD -i "$1-w" -m conntrack --ctstate NEW,INVALID -j DROP
}
A=; B=; mate=b
case $1 in strict) A=--random-fully;; both_strict) A=--random-fully; B=$A;; one_home) mate=c;; esac
router ra $A; router rb $B
for i in 1 2; do ip netns exec net python3 -I tools/stun.py 203.0.113.$i & done
sleep .5; mkfifo "$D/a" "$D/b"
play() { ip netns exec "$1" "$MEET" "$2" 8 203.0.113.1:3478 203.0.113.2:3478 < "$D/$3" > "$D/$3.out" 2>&1 & }
play a host a; H=$!; play $mate join b; G=$!
exec 8> "$D/a" 9> "$D/b"
until [ -s "$D/a.out" ] && [ -s "$D/b.out" ]; do sleep .1; done
head -1 "$D/a.out" >&9; sleep 2; head -1 "$D/b.out" >&8 # второй стучится раньше на 2 с
wait $H $G
case $1 in plain|one_home) want='играли: true, строгий: false';; *) want='не встретились, строгий: true';; esac
ok=1; grep -q "$want" "$D/a.out" || ok=0
[ "$1" = strict ] || grep -q "$want" "$D/b.out" || ok=0
[ $ok = 1 ] && echo "$1: верно" || echo "$1: !! создатель $(tail -1 "$D/a.out") | второй $(tail -1 "$D/b.out")"
rm -r "$D"
