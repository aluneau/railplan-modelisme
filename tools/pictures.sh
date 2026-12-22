#!/bin/bash
# Take again every picture and film of the documentation, from the application itself.
#   tools/pictures.sh [name…]      needs ffmpeg; writes docs/images, and docs/images/fr in French
set -eu
cd "$(dirname "$0")/.."
OUT=docs/images; mkdir -p $OUT/fr
TMP=$(mktemp -d); trap 'rm -rf "$TMP"' EXIT
cargo build --release -q -p railplan
WANTED=" $* "
wanted() { [ "$WANTED" = "  " ] || [[ "$WANTED" == *" $1 "* ]]; }
film() { # kind frames demo-spec
  rm -rf "$TMP/f"; mkdir "$TMP/f"
  RAILPLAN_DEMO="$3,film:$1:$2:$TMP/f" target/release/railplan >/dev/null 2>&1
}
still() { # name demo-spec
  wanted "$1" || return 0
  for lang in english french; do
    film still 1 "$lang,$2"
    [ $lang = english ] && to=$OUT || to=$OUT/fr
    ffmpeg -loglevel error -y -i "$TMP/f/0000.png" -vf scale=1440:-1:flags=lanczos -compression_level 9 $to/"$1".png
  done
}
gif() { # name kind frames width demo-spec [crop]
  wanted "${1#fr/}" || return 0
  film "$2" "$3" "$5"
  ffmpeg -loglevel error -y -framerate 15 -i "$TMP/f/%04d.png" -filter_complex \
    "${6:-}scale=$4:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=112:stats_mode=diff[p];[b][p]paletteuse=dither=none:diff_mode=rectangle" \
    $OUT/"$1".gif
}
still 3d          "showcase,operate,3d,near"
still build       "showcase"
still heights     "showcase,heights"
still scenery     "showcase,drawing"
still electricity "showcase,operate,dcc"
still wiring      "showcase,operate,dcc,sheet-turnout"
still cab         "showcase,operate,cab"
still dark        "showcase,operate,dark"
still designer    "designer"
still order       "showcase,owned,order"
still mountain    "mountain"
still bend        "bend"
still handlaid    "handlaid"
still clearance   "showcase,clearance"
still semaphores  "showcase,semaphores,operate,3d,signal"
still examples    "examples"
still tour        "tour"
gif   trains      orbit 150 800 "mountain,3d" "crop=iw:iw*0.62,"
gif   building    build 72  900 "english"
gif   fr/building build 72  900 "french"
ls -la $OUT $OUT/fr
