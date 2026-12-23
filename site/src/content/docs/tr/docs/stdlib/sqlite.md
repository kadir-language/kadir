---
title: "SQLite Veritabanı"
description: "sqlx 0.9.1 ve gömülü SQLite 3.54.1 ile parametreli sorgular."
---

KADİR, `sqlx 0.9.1` (`libsqlite3-sys 0.40.0`) üzerinden gömülü SQLite `3.54.1` kullanır.

> **Güvenlik Sınırı:** `kadir_db_calistir` ve `kadir_db_sorgula` ham SQL çalıştırır (`sqlx::AssertSqlSafe` kaçış uygulamaz). Kullanıcı verilerini daima `?` yer tutucuları ve `parametreleriyle` bağlayın:

```kadir title="veritabani.ak"
veritabanına "uygulama.db" dosyası üzerinden bağlan, bağlantıyı db olarak aklında tut.
paramlar ["Kadir"] olsun.
db üzerinde "INSERT INTO kullanicilar (ad) VALUES (?)" SQL komutunu paramlar parametreleriyle çalıştır.
db veritabanını kapat.
```
