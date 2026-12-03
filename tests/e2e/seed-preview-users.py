import json
import os
import re
import sqlite3
import sys
import time


DATABASE = '/tmp/workbine-preview.sqlite'
PASSWORD = 'workbine-preview-only'
# Bcrypt hash of the public, synthetic preview password above.
PASSWORD_HASH = '$2b$04$fPFMu.VcuWy943EaT7jfLupT0b.HYt0CFBxFNDmWCGa.qojotS.CO'

required_environment = {
    'APP_ENV': 'testing',
    'APP_URL': 'http://127.0.0.1:8000',
    'WORKBINE_BROWSER_PILOT': '1',
    'DB_CONNECTION': 'sqlite',
    'DB_DATABASE': DATABASE,
    'DATABASE_URL': f'sqlite://{DATABASE}',
    'MAIL_MAILER': 'log',
}
if any(os.environ.get(key) != value for key, value in required_environment.items()):
    raise SystemExit('Preview fixtures require the isolated SQLite application.')

action, token = sys.argv[1:]
if action not in ('create', 'cleanup') or not re.fullmatch(r'[0-9a-f]{20}', token):
    raise SystemExit('Expected a preview fixture action and unique token.')

accounts = {}
with sqlite3.connect(f'file:{DATABASE}?mode=rw', uri=True) as db:
    db.execute('PRAGMA foreign_keys = ON')
    for role in ('owner', 'contributor'):
        name = f'Preview {role}'
        username = f'preview-{role[0]}-{token}'
        email = f'{username}@example.test'
        if action == 'cleanup':
            db.execute('DELETE FROM users WHERE username = ?', (username,))
            continue

        now = int(time.time())
        user = db.execute(
            'INSERT INTO users (name, email, username, password, email_verified_at, created_at, updated_at) '
            'VALUES (?, ?, ?, ?, ?, ?, ?)',
            (name, email, username, PASSWORD_HASH, now, now, now),
        )
        accounts[role] = {
            'id': user.lastrowid,
            'name': name,
            'username': username,
            'email': email,
            'password': PASSWORD,
        }

if action == 'create':
    print(json.dumps(accounts))
