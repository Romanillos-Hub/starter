# language: es
# Los archivos son el segundo ejemplo del starter: cómo se suben, se
# sustituyen, se listan, se ven y se borran archivos guardados en el
# servidor. No hay issue de GitHub detrás; los escenarios se escribieron para
# la plantilla. Bórralo si el proyecto no guarda archivos.
Característica: Archivos
  Como persona que usa la aplicación
  quiero guardar archivos que solo yo pueda ver
  para tenerlos a mano desde cualquier sitio

  Salvo en el último escenario, he iniciado sesión.

  Escenario: Subo un archivo
    Cuando subo el archivo "acta.pdf"
    Entonces aparece en mi lista de archivos con su nombre, su tipo y su tamaño
    Y queda registrado que lo he subido

  Escenario: Veo mis archivos, el último que he cambiado primero
    Dado que he subido los archivos "lunes.txt" y "martes.txt", en ese orden
    Y que después he sustituido "lunes.txt"
    Cuando miro mi lista de archivos
    Entonces veo "lunes.txt" antes que "martes.txt"
    Y no veo archivos de otras personas

  Escenario: Veo los detalles de uno de mis archivos
    Dado que he subido el archivo "foto.png"
    Cuando abro el archivo "foto.png"
    Entonces veo su nombre, su tipo, su tamaño y cuándo lo subí

  Escenario: Veo una imagen, un PDF o un texto sin descargarlo
    Dado que he subido una imagen, un PDF y un texto
    Cuando abro cada uno
    Entonces puedo verlo en el navegador con un enlace que caduca en unos minutos

  Escenario: Descargo uno de mis archivos
    Dado que he subido el archivo "presupuesto 2026.pdf"
    Cuando lo descargo
    Entonces recibo el mismo contenido con el nombre "presupuesto 2026.pdf"

  Escenario: Sustituyo uno de mis archivos por otro
    Dado que he subido el archivo "borrador.txt"
    Cuando lo sustituyo por el archivo "final.pdf"
    Entonces el archivo se llama "final.pdf" y tiene el contenido nuevo
    Y el contenido anterior se borra del almacenamiento
    Y queda registrado que lo he sustituido

  Escenario: Borro uno de mis archivos
    Dado que he subido el archivo "para tirar.txt"
    Cuando lo borro
    Entonces ya no aparece en mi lista de archivos
    Y si intento abrirlo me dice que no existe
    Y su contenido se borra del almacenamiento

  Escenario: El tipo lo decide el contenido, no el nombre
    Cuando subo un texto con el nombre "foto.png"
    Entonces queda guardado como texto
    Y una página web o una imagen SVG solo se pueden descargar, nunca ver en el navegador

  Escenario: Un archivo ocupa como mucho 10 MB
    Cuando subo un archivo de más de 10 MB
    Entonces no se guarda y me avisa de que un archivo admite como mucho 10 MB

  Escenario: Un archivo vacío no se sube
    Cuando subo un archivo vacío
    Entonces no se guarda y me avisa de que el archivo está vacío

  Escenario: Un enlace para ver o descargar sirve para un solo archivo y caduca
    Dado que tengo el enlace para descargar uno de mis archivos
    Cuando lo uso para otro archivo, lo modifico o lo uso cuando ha caducado
    Entonces no recibo ningún contenido

  Escenario: El archivo de otra persona no existe para mí
    Dado que otra persona ha subido el archivo "privado.txt"
    Cuando intento abrirlo, descargarlo, sustituirlo o borrarlo
    Entonces me dice que no existe
    Y el archivo de esa persona sigue igual

  Escenario: Una persona administradora ve y cambia los archivos de cualquiera
    Dado que otra persona ha subido el archivo "revisar.txt"
    Y que tengo el rol de administradora
    Cuando miro la lista de archivos
    Entonces veo "revisar.txt"
    Y puedo abrirlo, descargarlo y sustituirlo

  Escenario: Sin iniciar sesión no puedo ver ningún archivo
    Dado que no he iniciado sesión
    Cuando miro la lista de archivos
    Entonces me pide que inicie sesión
