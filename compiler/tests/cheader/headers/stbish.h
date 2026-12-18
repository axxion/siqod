/* stbish.h: a single-file library in the style of the stb libraries (written for the tests): the header part declares, the part under
   an `#ifdef STBISH_IMPLEMENTATION` is code, and every declaration goes through a decoration macro. */
#ifndef STBISH_INCLUDE_H
#define STBISH_INCLUDE_H

#define STBISH_VERSION 2

#ifdef STBISH_STATIC
#define STBIDEF static
#else
#define STBIDEF extern
#endif

enum {
   STBI_default = 0,
   STBI_grey       = 1,
   STBI_grey_alpha = 2,
   STBI_rgb        = 3,
   STBI_rgb_alpha  = 4
};

typedef unsigned char stbi_uc;
typedef unsigned short stbi_us;

typedef struct
{
   int      (*read)  (void *user,char *data,int size);
   void     (*skip)  (void *user,int n);
   int      (*eof)   (void *user);
} stbi_io_callbacks;

STBIDEF stbi_uc *stbi_load_from_memory(stbi_uc const *buffer, int len, int *x, int *y, int *channels_in_file, int desired_channels);
STBIDEF stbi_uc *stbi_load_from_callbacks(stbi_io_callbacks const *clbk, void *user, int *x, int *y, int *channels_in_file, int desired_channels);
STBIDEF stbi_uc *stbi_load(char const *filename, int *x, int *y, int *channels_in_file, int desired_channels);
STBIDEF stbi_us *stbi_load_16(char const *filename, int *x, int *y, int *channels_in_file, int desired_channels);
STBIDEF float *stbi_loadf(char const *filename, int *x, int *y, int *channels_in_file, int desired_channels);
STBIDEF void stbi_image_free(void *retval_from_stbi_load);
STBIDEF int stbi_info(char const *filename, int *x, int *y, int *comp);
STBIDEF const char *stbi_failure_reason(void);
STBIDEF void stbi_set_flip_vertically_on_load(int flag_true_if_should_flip);

#endif

#ifdef STBISH_IMPLEMENTATION
static int stbi__x;
STBIDEF const char *stbi_failure_reason(void)
{
   return "no reason";
}
#endif
