#!/bin/sh
trap '' PIPE
{ sleep 30; kill -TERM $$; } </dev/null >/dev/null 2>&1 &
watchdog=$!
trap 'kill "$watchdog" 2>/dev/null' EXIT
drain() {
  : > replayed
  exec >&-
  cat >> stdin.jsonl
  : > finished
}
while IFS= read -r frame <&3; do
  case "$frame" in
    '{"replay":"await",'*)
      fragment=${frame#'{"replay":"await",'}
      fragment=${fragment%'}'}
      while :; do
        IFS= read -r awaited || exit 1
        printf '%s\n' "$awaited" >> stdin.jsonl
        case "$awaited" in *"$fragment"*) break ;; esac
      done
      ;;
    '{"replay":"respond",'*)
      case "$awaited" in *'"id":'*) ;; *) exit 1 ;; esac
      id=${awaited#*'"id":'}
      id=${id%%,*}
      id=${id%%'}'*}
      printf '{"id":%s,%s\n' "$id" "${frame#'{"replay":"respond",'}"
      ;;
    '{"replay":"exit","code":'*)
      code=${frame#'{"replay":"exit","code":'}
      drain
      exit "${code%'}'}"
      ;;
    *) printf '%s\n' "$frame" ;;
  esac
done 3< frames.jsonl
drain
