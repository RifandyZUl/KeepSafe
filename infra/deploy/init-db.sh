#!/bin/sh
# Runs once, on an empty database volume. The app gets an ordinary role that owns
# only its own database, so a hole in the app is not a hole in the whole server.
# The superuser loses its password: it works only from inside this container.
set -eu
psql -v ON_ERROR_STOP=1 -v password="$POSTGRES_PASSWORD" <<'SQL'
CREATE ROLE keepsafe LOGIN PASSWORD :'password';
CREATE DATABASE keepsafe OWNER keepsafe;
ALTER ROLE postgres PASSWORD NULL;
SQL
