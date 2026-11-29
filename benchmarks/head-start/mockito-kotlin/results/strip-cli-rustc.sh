#!/bin/sh
compiler="$1"
shift
case " $* " in
  *" --crate-name struo "*" --crate-type bin "*) exec "$compiler" "$@" -C strip=debuginfo ;;
  *) exec "$compiler" "$@" ;;
esac
