# language: es
# Con las actividades, el ejemplo del starter para un producto con
# organizaciones: cámbialo por las historias reales del proyecto. No hay issue
# de GitHub detrás; los escenarios se escribieron para la plantilla.
Característica: Organizaciones
  Como persona que lleva una asociación
  quiero tener en un sitio a quienes forman parte de ella
  para que cada cual vea solo lo de su organización

  Salvo que se diga otra cosa, he iniciado sesión.

  Escenario: Registro una organización
    Cuando registro la organización "Vecinas de Romanillos"
    Entonces aparece en mi lista de organizaciones
    Y soy su gestora

  Escenario: Una organización ajena no existe para mí
    Dado que otra persona ha registrado la organización "Club de ajedrez"
    Cuando miro mi lista de organizaciones
    Entonces no la veo
    Y si intento abrirla me dice que no existe

  Escenario: Le cambio el nombre a una organización
    Dado que soy gestora de la organización "Vecinas"
    Cuando le cambio el nombre a "Vecinas de Romanillos"
    Entonces todo el mundo la ve con el nombre nuevo

  Escenario: Añado a alguien que ya tiene cuenta
    Dado que soy gestora de una organización
    Cuando añado a Bea con su correo
    Entonces aparece entre los miembros
    Y la organización aparece en la lista de Bea

  Escenario: No puedo añadir a quien no tiene cuenta
    Dado que soy gestora de una organización
    Cuando añado un correo con el que nadie tiene cuenta
    Entonces no se añade y me avisa de que no hay nadie con ese correo

  Escenario: Nadie está dos veces en una organización
    Dado que Bea ya es miembro de mi organización
    Cuando la añado otra vez
    Entonces no se añade y me avisa de que ya está

  Escenario: Solo las gestoras cambian la organización y a sus miembros
    Dado que soy miembro de una organización, pero no gestora
    Cuando intento cambiarle el nombre, añadir a alguien o hacer gestora a otra persona
    Entonces no cambia nada y me avisa de que solo pueden hacerlo las gestoras

  Escenario: Hago gestora a otra persona
    Dado que Bea es miembro de mi organización
    Cuando la hago gestora
    Entonces Bea puede gestionar la organización
    Y puedo dejar de ser gestora yo

  Escenario: La última gestora no puede irse
    Dado que soy la única gestora de una organización
    Cuando intento irme o dejar de ser gestora
    Entonces sigo siendo su gestora
    Y me avisa de que antes tengo que hacer gestora a otra persona

  Escenario: Quien se va deja libres sus plazas
    Dado que Bea está apuntada a una actividad y es la responsable de otra
    Cuando Bea se va de la organización
    Entonces su plaza queda libre
    Y la otra actividad se queda sin responsable
