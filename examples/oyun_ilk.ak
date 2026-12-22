bir oyun oluştur:
    pencerenin başlığı "KADİR - İlk Oyunum" olsun.
    pencerenin genişliği 1280 olsun.
    pencerenin yüksekliği 720 olsun.

    oyuncu oluştur:
        konumu 100 ve 300 olsun.
        boyutu 50 ve 50 olsun.
        rengi mavi olsun.
    tamamdır.

    altın oluştur:
        konumu 200 ve 300 olsun.
        boyutu 32 ve 32 olsun.
        rengi sarı olsun.
    tamamdır.

    duvar oluştur:
        konumu 500 ve 200 olsun.
        boyutu 40 ve 250 olsun.
        rengi kırmızı olsun.
    tamamdır.

    oyun her karede:
        ekranı koyu gri renkle temizle.

        klavyede sağ ok basılı mı? öyleyse:
            oyuncuyu sağa doğru 200 * geçen_süre kadar hareket ettir.
        tamamdır.

        klavyede sol ok basılı mı? öyleyse:
            oyuncuyu sola doğru 200 * geçen_süre kadar hareket ettir.
        tamamdır.

        oyuncu ile duvar çarpışıyor mu? öyleyse:
            oyuncuyu sola doğru 200 * geçen_süre kadar hareket ettir.
        tamamdır.

        oyuncu ile altın çarpışıyor mu? öyleyse:
            "puan.wav" sesini çal.
            "Puan toplandı!" de.
            oyunu durdur.
        tamamdır.

        duvarı çiz.
        altını çiz.
        oyuncuyu çiz.
        "KADİR - İlk Oyunum" yazısını ekrana çiz.
    tamamdır.

    oyunu başlat.
tamamdır.
