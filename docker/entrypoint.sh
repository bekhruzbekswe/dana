#!/bin/sh
set -eu

mkdir -p /var/log/dana /run/dana /etc/nginx/conf.d/dana /srv/dana/projects

nginx

exec /usr/local/bin/danad
