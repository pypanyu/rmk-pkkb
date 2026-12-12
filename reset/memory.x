MEMORY
{
  /* nRF52840 + Adafruit nRF52 (UF2) bootloader：应用从 0x1000 开始
     这个重置固件很小，只给 8K 代码空间，超了直接链接报错 */
  FLASH : ORIGIN = 0x00001000, LENGTH = 8K
  RAM : ORIGIN = 0x20000008, LENGTH = 255K
}
