#!/bin/sh
# Rejoue la série du banc haute disponibilité comme la production : compilation en Linux musl
# (rust:1-alpine, hors ligne, registre cargo du poste en lecture seule, volume de compilation à part
# `moli-banc-hd-target`), tests dans le conteneur de compilation, puis chaque mesure dans trois
# conteneurs neufs limités à 2 CPU et 128 Mio, sans échange. La série retient la médiane des trois
# essais, et pour un pire cas (`_max`), le pire des trois (tests/benchmarks/memoire-banc/scripts/mediane.py,
# repris tel quel). Sorties dans sorties/linux/ (environ 30 min).
#
# Le banc inclut trois fichiers du banc mémoire (outils, maison, valeurs) : les deux arbres sont
# copiés dans le conteneur, à leur place relative. Colima ne monte que le dossier personnel : les
# sources passent par `docker cp`.
# Usage : sh tests/benchmarks/haute-dispo-banc/scripts/linux.sh [section …]
set -eu
P=$(cd "$(dirname "$0")/.." && pwd)
T=$(cd "$P/../../.." && pwd)
O="$P/sorties/linux"
rm -rf "$P/linux-bins"; mkdir -p "$O"
ID=$(docker create -v "$HOME/.cargo/registry:/usr/local/cargo/registry:ro" -v moli-banc-hd-target:/target \
  -w /w/tests/benchmarks/haute-dispo-banc rust:1-alpine sh -c '
  set -e
  mkdir -p /out
  CARGO_TARGET_DIR=/target cargo test --release --offline 2>&1 | grep -E "^test |test result|^error" || true
  CARGO_TARGET_DIR=/target cargo build --release --offline 2>&1 | grep -E "^error|Finished" || true
  cp /target/release/banc-haute-dispo /out/banc-haute-dispo
  rustc --version')
COPYFILE_DISABLE=1 tar --no-xattrs --no-mac-metadata -C "$T" -s ',^tests,w/tests,' -cf - tests/benchmarks/haute-dispo-banc/Cargo.toml tests/benchmarks/haute-dispo-banc/Cargo.lock \
  tests/benchmarks/haute-dispo-banc/src tests/benchmarks/memoire-banc/src | docker cp - "$ID:/"
docker start -a "$ID" | tee "$O/tests.txt"
docker cp "$ID:/out" "$P/linux-bins" >/dev/null
docker rm "$ID" >/dev/null

lancer() { # lancer <section> [échelle] : trois conteneurs neufs, la médiane des trois
  for k in 1 2 3; do
    C=$(docker create --cpuset-cpus=0,1 --memory=128m --memory-swap=128m alpine:3 /bin/banc "$@")
    docker cp "$P/linux-bins/banc-haute-dispo" "$C:/bin/banc" >/dev/null
    docker start -a "$C" > "$P/linux-bins/essai-$k.txt" 2>&1 || true
    docker inspect -f 'CONTENEUR|{{.State.OOMKilled}}|{{.State.ExitCode}}' "$C" >> "$P/linux-bins/essai-$k.txt"
    docker rm "$C" >/dev/null
  done
  python3 -I "$T/tests/benchmarks/memoire-banc/scripts/mediane.py" "$P/linux-bins/essai-1.txt" "$P/linux-bins/essai-2.txt" "$P/linux-bins/essai-3.txt"
}

SECTIONS=${*:-"copie pont distant rattrapage resync instantane jetons stockage"}
for s in $SECTIONS; do
  case $s in copie|instantane) E="1 10" ;; *) E="1" ;; esac
  for e in $E; do lancer "$s" "$e" > "$O/$s-x$e.txt" 2>&1; done
done
{
  echo "machine : $(sysctl -n machdep.cpu.brand_string 2>/dev/null || uname -m)"
  echo "docker : $(docker info --format '{{.ServerVersion}} · {{.NCPU}} CPU · {{.MemTotal}} o')"
  echo "conteneurs : 2 CPU, 128 Mio sans échange, trois essais par mesure (médiane ; le pire pour _max)"
  echo "charge à la fin de la série : $(uptime | sed 's/.*load averages*: //')"
} > "$O/machine.txt" 2>&1
grep -h CONTENEUR "$O"/*.txt | sort | uniq -c
echo FINI
