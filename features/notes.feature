# language: es
# Las notas son el ejemplo del starter: cámbialas por la primera historia real
# del proyecto. No hay issue de GitHub detrás; los escenarios se escribieron
# para la plantilla.
Característica: Notas
  Como persona que usa la aplicación
  quiero escribir notas que solo yo pueda ver
  para guardar lo que no quiero olvidar

  Salvo en el último escenario, he iniciado sesión.

  Escenario: Escribo una nota
    Cuando escribo una nota con el título "Lista de la compra" y el texto "Pan y aceite"
    Entonces la nota aparece en mi lista de notas
    Y queda registrado que la he escrito

  Escenario: Veo mis notas, la última que he editado primero
    Dado que he escrito las notas "Lunes" y "Martes", en ese orden
    Y que después he editado "Lunes"
    Cuando miro mi lista de notas
    Entonces veo "Lunes" antes que "Martes"
    Y no veo notas de otras personas

  Escenario: Si tengo muchas notas, las veo por partes
    Dado que he escrito más notas de las que caben de una vez
    Cuando miro mi lista de notas
    Entonces veo las últimas y puedo cargar más
    Y al cargarlas todas veo cada nota una sola vez

  Escenario: Leo una de mis notas
    Dado que he escrito la nota "Ideas" con el texto "Una por línea"
    Cuando abro la nota "Ideas"
    Entonces veo su título, su texto y cuándo la escribí

  Escenario: Edito una de mis notas
    Dado que he escrito la nota "Borrador"
    Cuando le cambio el título a "Versión final" y el texto a "Lista"
    Entonces la nota tiene el título "Versión final" y el texto "Lista"
    Y su fecha de edición es posterior a la de creación
    Y queda registrado que la he editado

  Escenario: Borro una de mis notas
    Dado que he escrito la nota "Para tirar"
    Cuando la borro
    Entonces ya no aparece en mi lista de notas
    Y si intento abrirla me dice que no existe
    Y queda registrado que la he borrado

  Escenario: El título es obligatorio
    Cuando escribo una nota con el título "   "
    Entonces no se guarda y me avisa de que el título es obligatorio

  Escenario: El título tiene como mucho 120 caracteres
    Cuando escribo una nota con un título de 121 caracteres
    Entonces no se guarda y me avisa de que el título admite como mucho 120 caracteres

  Escenario: El texto tiene como mucho 10.000 caracteres
    Cuando escribo una nota con un texto de 10.001 caracteres
    Entonces no se guarda y me avisa de que el texto admite como mucho 10.000 caracteres

  Escenario: Al editar una nota se aplican las mismas reglas
    Dado que he escrito la nota "Correcta"
    Cuando le dejo el título vacío
    Entonces no se guarda el cambio y la nota sigue llamándose "Correcta"

  Escenario: La nota de otra persona no existe para mí
    Dado que otra persona ha escrito la nota "Privada"
    Cuando intento abrirla, editarla o borrarla
    Entonces me dice que no existe
    Y la nota de esa persona sigue igual

  Escenario: Una persona administradora ve y cambia las notas de cualquiera
    Dado que otra persona ha escrito la nota "Revisar"
    Y que tengo el rol de administradora
    Cuando miro la lista de notas
    Entonces veo "Revisar"
    Y puedo abrirla y editarla

  Escenario: No puedo escribir dos notas con el mismo identificador
    Dado que he escrito una nota con un identificador
    Cuando escribo otra nota con el mismo identificador
    Entonces no se guarda y me avisa de que esa nota ya existe
    Y la primera nota sigue igual

  Escenario: Sin iniciar sesión no puedo ver ninguna nota
    Dado que no he iniciado sesión
    Cuando miro la lista de notas
    Entonces me pide que inicie sesión
