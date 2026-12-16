# language: es
# Ejemplo del starter: ver organizations.feature.
Característica: Actividades
  Como gestora de una organización
  quiero publicar actividades con plazas
  para que sus miembros se apunten sin que yo lleve la cuenta

  Salvo que se diga otra cosa, he iniciado sesión y soy miembro de la
  organización.

  Escenario: Preparo una actividad y la publico
    Dado que soy gestora
    Cuando preparo la actividad "Excursión a la laguna" con 12 plazas
    Entonces se guarda como borrador
    Y cuando la publico, los miembros pueden apuntarse

  Escenario: Un borrador solo lo ven las gestoras
    Dado que hay una actividad en borrador
    Cuando un miembro que no es gestora mira las actividades
    Entonces no la ve
    Y si intenta abrirla le dice que no existe

  Escenario: Una actividad no puede acabar antes de empezar
    Dado que soy gestora
    Cuando preparo una actividad que acaba antes de empezar
    Entonces no se guarda y me avisa de que tiene que acabar después de empezar

  Escenario: Pongo y quito a la persona responsable
    Dado que soy gestora y Bea es miembro
    Cuando pongo a Bea de responsable de una actividad
    Entonces quien ve la actividad ve que pregunta por Bea
    Y cuando la quito, la actividad se queda sin responsable

  Escenario: La responsable es alguien de la organización
    Dado que soy gestora
    Cuando pongo de responsable a alguien de otra organización
    Entonces no se guarda y me avisa de que no es miembro

  Escenario: Veo las actividades por fecha o por título
    Dado que hay varias actividades
    Cuando las ordeno por fecha o por título, en un sentido o en el otro
    Entonces las veo en ese orden, sin que falte ni se repita ninguna

  Escenario: Veo solo las actividades de un estado
    Dado que hay actividades publicadas y canceladas
    Cuando pido solo las canceladas
    Entonces no veo las demás

  Escenario: Cancelo una actividad diciendo el motivo
    Dado que soy gestora de una actividad publicada
    Cuando la cancelo con el motivo "Hay aviso de tormenta"
    Entonces los miembros ven que está cancelada y por qué
    Y sin motivo no se cancela

  Escenario: Me apunto a una actividad
    Dado que hay una actividad publicada con plazas
    Cuando me apunto
    Entonces ocupo una plaza
    Y la actividad aparece en mis inscripciones

  Escenario: La última plaza no se ocupa dos veces
    Dado que a una actividad le queda una plaza
    Cuando dos personas se apuntan a la vez
    Entonces una se apunta
    Y a la otra le avisa de que no quedan plazas

  Escenario: No me apunto dos veces a la misma actividad
    Dado que ya me he apuntado a una actividad
    Cuando me apunto otra vez
    Entonces no ocupo otra plaza y me avisa de que ya estoy

  Escenario: Me borro de una actividad y mi plaza queda libre
    Dado que me he apuntado a una actividad completa
    Cuando me borro
    Entonces queda una plaza libre para otra persona
