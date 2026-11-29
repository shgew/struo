#!/bin/sh
compiler="$1"
shift
case " $* " in
  *" --crate-name struo "*) exec "$compiler" "$@" -C strip=debuginfo ;;
  *) exec "$compiler" "$@" ;;
esac
