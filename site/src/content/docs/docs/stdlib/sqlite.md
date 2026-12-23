---
title: "SQLite Database"
description: "Parameterized SQLite queries via sqlx 0.9.1 and SQLite 3.54.1."
---

KADIR embeds SQLite `3.54.1` via `sqlx 0.9.1` (`libsqlite3-sys 0.40.0`).

> **Security Boundary:** `kadir_db_calistir` and `kadir_db_sorgula` execute raw SQL strings (`sqlx::AssertSqlSafe` does not sanitize SQL). Always pass user data through `?` placeholders and `parametreleriyle`:

```kadir title="veritabani.ak"
veritabanına "uygulama.db" dosyası üzerinden bağlan, bağlantıyı db olarak aklında tut.
paramlar ["Kadir"] olsun.
db üzerinde "INSERT INTO kullanicilar (ad) VALUES (?)" SQL komutunu paramlar parametreleriyle çalıştır.
db veritabanını kapat.
```
