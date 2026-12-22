veritabanına "uygulama.db" dosyası üzerinden bağlan, bağlantıyı db olarak aklında tut.

db üzerinde "CREATE TABLE IF NOT EXISTS kullanicilar (id INTEGER PRIMARY KEY, ad TEXT)" SQL komutunu çalıştır.

paramlar ["Kadir"] olsun.
db üzerinde "INSERT INTO kullanicilar (ad) VALUES (?)" SQL komutunu paramlar parametreleriyle çalıştır.

db üzerinde "SELECT id, ad FROM kullanicilar" SQL sorgusunu sorgula, sonucu satirlar olarak aklında tut.
satirlar de.

db veritabanını kapat.
